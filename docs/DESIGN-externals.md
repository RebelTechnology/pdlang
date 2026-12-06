# DESIGN — Pd externals: the shim, the descriptor, the two seams (design spike; G3 carve-out, DEL8a, DEL8b)

Status: design and measurement only; no compiler, harness, CI or gate file changed. Pd modes only (`-fcompat=libpd`,
`-fcompat=pdlang`): hvcc has no such classes and keeps refusing them. A third-party external is pre-existing compiled C that
pdlang LINKS and never emits (GOALS G3 carve-out); pdlang emits the call sites and the host-placed state, the `m_pd.h` shim
is hand-written C, and clang builds the external and the shim. Arbitrary user-supplied externals stay out: only a curated,
generator-processed set with committed descriptors is in scope. `docs/PROPOSAL-EXTERNALS.md` is the earlier sketch; this
document supersedes its sections 3 and 4 where they differ.

**Sources and how every number was made.** pdlang files are cited as `path:line` of this tree; Pd files as `src/<file>.c` /
`extra/<dir>/<file>.c` of Pd 0.56-5 (`f009fd8d`, `sh harness/pd_src.sh`); cyclone is `pd-cyclone` `9bc7fd1`
(`/work/pd-libs/pd-cyclone`, `cyclone_objects/binaries/{audio,control}/*.c`, `shared/`); ELSE is
`pd-else` `ea4610c`. The 2026-11-12 inventory is `git show 35ea9b65:harness/evidence/libinv-2026-11-12/{INVENTORY.md,library-objects.tsv,report.txt}`.
Measured with the scripts kept in the spike's evidence directory (the task report names its path); each is cited by file name:
`proto/` (`shim.c`, `descgen.c`, `build.sh`, `run_all.sh`, `oracle_lets.sh`, `bob_ser.sh`: the prototype of section 4),
`census_api.py` (the `m_pd.h` calls per source file), `coverage.py` + `rule.py` + `tiers.py` + `census_table.py` (DEL8b's rule),
`armbuild.sh`, `gccbuild.sh`, `wasmbuild.sh` (the cross-compile checks), `plan_files_check.sh` (every file section 5 names).
The image's `libpd.a` is a `-ffast-math` build (`docs/TOOLCHAIN.md`); `ar t /opt/libpd/lib/libpd.a` holds `bob~.o bonk~.o
choice.o fiddle~.o loop~.o lrshift~.o pique.o pd~.o sigmund~.o stdout.o`, and `libpd_init` calls their `*_setup` (`nm z_libpd.o`
shows `bob_tilde_setup`, `choice_setup`, `lrshift_tilde_setup`, ... undefined in it). Unknowns are listed in section 7 (C6).

## 1. Answers

Each answer: the decision, what it rests on, what stays unknown.

### 1.1 K8: `getbytes` / `resizebytes` / `freebytes` against a host-placed block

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
  rule does not cover, is refused with the arguments named (as a size not known at descriptor time is refused: DEL8a).
- `heap_msg` is what message methods may allocate later (`choice`'s `add` grows its template vector with `resizebytes`,
  `extra/choice/choice.c:67-68`; nothing bounds how many `add`s a patch sends). It is a per-class cap written in the
  descriptor by the person who audits the class (default 16 KiB), K8's "compile-time caps where Pd is unbounded". An
  allocation that does not fit is **not served**: the shim posts once per instance (`pdlang: <class> heap full (<n> bytes
  requested), message dropped`) and abandons the method call by `longjmp` to the frame the call site set; the instance state
  stays as the external left it before the failing allocation (`choice_add` allocates first, so a failed `add` changes
  nothing). Listed as a `docs/DESIGN-compat.md` deviation row with a probe (section 3).
- An external that allocates **in `perform`** (`dsp_add`'s routine): the shim serves it from the same heap (a perform-time
  `getbytes` is legal C), but an allocation that does not fit in `perform` returns the call, zeroes the unit's outputs for
  that tick and posts once. The generator runs a short audio probe (zero, noise and a ramp input, 16 ticks) with allocation
  tracing and writes `alloc_in_perform: yes/no` in the descriptor; `yes` is accepted only with a `heap_perform` cap and is a
  second deviation row. None of the five DEL8a classes allocates in `perform` (`lrshift~`, `avg~`: not at all; `bob~`,
  `peakamp~`, `choice`: only `getbytes` / `resizebytes` in the constructor or a message method).
- `malloc`, `calloc`, `realloc`, `free` called directly by an external are refused (K8: no internal allocation): 7 of the
  201 cyclone classes (1.8).
- The class and symbol tables (`class_new`, `class_addmethod`, `gensym`) live in the ctx too, in one `ext_shim` block per ctx
  (caps of the native and wasm32 library: 32 classes, 64 methods per class, 256 symbols; the Cortex-M library's are in 1.1a).
  `setup` runs once per `pdlang_init`, so a second `pdlang_init` on the same ctx rebuilds them (STATE-ABI: init
  "also RESETS all state", `docs/STATE-ABI.md:66`).

*Rests on.* `docs/STATE-ABI.md:56-66,117-125` (the host allocates the ctx; blocks are addressed through a table stored at
init, so a ctx holds absolute pointers already and is not relocatable after init: an external's pointers are no new
restriction); `docs/DESIGN-memory.md` 2.1 and 6 and `lower/rt.rs:56,120,253,440` (`StateAlloc`: a slot of 256 words or more
gets a block of its own); `docs/DESIGN-block-unit.md` 5 (units' host-placed buffers); `GOALS.md` K8; the prototype's arena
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
  (`pdlang: <class> outlet <n> emitted an undeclared shape`): a deviation row. The five DEL8a classes emit floats only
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
`TASKS.md`'s note on `build_queue::bq_passes`: pass 0 (fully unrolled) runs before pass 1 (memo) and every analysis reads
pass 0, so **the `ExtCall` arm and the ext-out procedures must be visible to pass 0's analyses** (a busy-key, a cell
reachability, `MAX_QUEUE_STMTS` / `MAX_QUEUE_FLAT_STMTS` counting): DE5's first step reads `build_queue.rs` `bq_passes` and the
nine files `git grep -ln 'QStmt::StoreAt\|QE::CellAt' crates` names, and adds the arm to each. *Unknown:* whether an analysis
that walks only `QTarget::body` (not `procs`) under-counts the ext-out procedures; found out by DE5's first test, a patch
whose external's downstream holds a `[delay]`.

### 1.3 The shim: the `m_pd.h` census

The shim implements the functions Pd's own `m_pd.h` (unmodified, vendored; `struct _signal`, `t_atom`, `t_object` layouts are
therefore Pd's) declares. Census of what the candidates call (`census_api.py` over each source; `census_table.py` for the
cyclone files; counts are source FILES that call the function, `class_new` = one per class file):

| Function | DEL8a's five | 109 admitted cyclone files | Behaviour |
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
shim are compiled by clang for the target as **non-DSP, non-emitted pieces** (GOALS G3 carve-out) into one static library per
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
`-fmath=host` hooks (those apply to emitted code only): the OWL link needs newlib's libm, a flash-size question for the operator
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
(`libpd_init` runs their `*_setup`), so their oracle needs nothing. For a cyclone class (`avg~`, `peakamp~`, and every DEL8b
class) the suite's linked-C oracle (`tests/oracle/libpd_c.c`, a row's `ORACLE_C` argument) is built with the class's C
compiled against the image's `m_pd.h` and its `*_setup` called after `libpd_init`, while libpd's start-up print hook still
drops every post (a class's setup-time posts belong to loading the class, and pdlang runs no setup). The pdlang side of a
row is linked by `tests/tools/render.sh` with `externals/shim/pdshim.c` and the same C for each `<class>_setup` the
compiled object imports. The
prototype did the same on `harness/forms/pd_classes.c` (`proto/oracle_lets.sh`): `avg~`, `peakamp~` created by libpd with the
cyclone objects linked, the lets read through `obj_issignalinlet`, identical to the shim's (4.1).

The expected margin: the external's C is the same in both sides; pdlang's build compiles it without fast-math (C4), libpd's copy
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

### 1.7 DEL8a's externals

| External | Source (licence) | Lets in -> out | Kind | Why | thumbv7em `-Os` |
|---|---|---|---|---|---|
| **`lrshift~`** | `extra/lrshift~/lrshift~.c`, 80 lines (Pd, BSD) | `s` -> `s` | signal-only | the smallest signal external: one creation float, `CLASS_MAINSIGNALIN`, `dsp_add`, no state, no method; calls `signal_setmultiout` with one channel; already in libpd | 494 B |
| **`bob~`** | `extra/bob~/bob~.c`, 258 lines (Pd, BSD, "BSD license" in the file) | `sss` -> `s` | signal lets, five message methods (`saturation`, `oversample`, `clear`, `print`, `error`) | a real stateful filter: three signal inlets by `inlet_new`, `double` Runge-Kutta, `pd_compatibilitylevel`, `post`; shows methods on a signal object; already in libpd | 2238 B (soft double) |
| **`choice`** | `extra/choice/choice.c`, 128 lines (Pd, MSP's permission notice, retained in the file) | `c` -> `c:float` | control-only | `A_GIMME` method (`add`), `list` method, `resizebytes` in a message method (the K8 case), `post` in `print`, `log` / `sqrt`; already in libpd | 1173 B |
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
deterministic: no GUI, no files, no threads, no wall-clock reads; `peakamp~`'s clock is logical. Rejected for DEL8a: `bonk~`
(files, `canvas_open`; `clock_gettimesince`), `pd~` (a subprocess), `pique` (`garray_*`), `sigmund~` / `fiddle~` (1938 / 1838
lines, `mayer_realfft`, `pd_fft`, `garray`; DEL8b candidates after the generator is proven), `loop~` (signal-only, 169 lines,
adds nothing `lrshift~` + `bob~` do not).

### 1.8 DEL8b: the target library, the rule, the counts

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
**driven by coverage**: `python3 -I tiers.py ...` gives the tiers (`tiers_out.txt`): the 25 API names the five DEL8a classes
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
patch loads; DE3's first probe measures it with an external that posts from `dsp` and from a method, and the init sequence
follows the measurement (the five DEL8a classes show no difference: their `dsp` only records the rate and the chain). Pd gives an unconnected signal inlet a scalar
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
host messages at the tick start (K4, section 3), no reblocked canvas around it (refused by name until BT4), the DSP-loop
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
`control/{bounds,build_queue,qsim,queue,range,t4,text}.rs` and the test file `mtabrange_cycle159_tests.rs`; with `QueuePlan`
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
- **The header.** On the base, `-emit-header` refused every object that imports a `pdlang_ext_*` symbol (`the module has the
  entry point 'pdlang_ext_start' that -emit-header does not know`), so the imports are now declared (`header.rs`
  `EXT_IMPORTS`, from the signatures of `pdshim.c`), with the comment block that names each class, its setup symbol and
  the library. A patch without externals gets the header byte for byte as before (a unit test on `examples/host-c/tone.pd`).
- **Linking for thumbv7em.** An `avg~` patch (`-fmath=host -fprecision=single`) links with `arm-none-eabi-gcc`; sizes and the
  soft-double and libm calls of each class are in `docs/OWL-PROFILING.md` section 11. `.text` +14,552 bytes over the same
  graph without the external (`--gc-sections`), `.bss` +175,256 (the shim's state), no soft-double helper the baseline lacks.
- **Is an integer pair for the clock entries worth a task? Not now.** `pdlang_ext_set_systime` and `pdlang_ext_clock_take` take
  and return a `double`; in the `peakamp~` image the soft-double calls of the clock path are in `clock_delay`,
  `pdlang_ext_clock_fire`, `pdlang_ext_clock_take`, `peakamp_dsp` / `peakamp_new` and two functions of the object. The helper
  *set* the link holds does not change (the object's own double queue time under `-fprecision=single` and any stdio need the
  same helpers), so an integer pair would save no code size; it would save the calls per tick of a patch that has a clock
  class, which is a cycle count nobody has (D16). Revisit it when a pedal run of a `peakamp~` patch shows those calls.

### 2.10 The descriptor path

A user's own external reaches the compiler as a descriptor file, without a change to the compiler (D126): `pdlang -c
--ext-path=<dir> patch.pd` (repeatable, also `--ext-path <dir>`; the render commands take it too, which `harness/plibpd.py
--pdlang-arg=--ext-path=<dir>` passes).

- **Search order.** After the load, `compile::build` (`crates/pdlang-codegen/src/compile.rs`, `with_ext_path`) hands the
  class names of the loaded patch's boxes (abstractions and sub-patches inlined) to `ExtClass::load_ext_path`
  (`crates/pdlang-control/src/control/ext.rs`): for each name, the first `<dir>/<class>.desc` in command-line order is read,
  validated by the same `parse_descriptor` as the built-in ones and registered; `ext_class` then answers a loaded descriptor
  before a built-in one, so a loaded descriptor of a built-in class replaces it, with one `pdlang: warning:` naming both
  files (D125). A descriptor equal to the built-in one (a directory holding a copy of `externals/descriptors/`) is not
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
  built-in class and `Clip~` loads its descriptor, each its own class (`extpath_cycle287_tests.rs`
  `vanilla_clip_and_cyclone_clip_are_two_classes`; the listing test pins the macOS case on any host).
- **The registry is the process's.** The control plan runs on a thread of its own (`ControlPlan::build`, a larger stack), so
  a thread-local table would not reach it; loaded descriptors go into one process-wide list that is never shrunk (the
  `&'static ExtClass` a lookup returns stays valid). The command-line driver compiles one patch per process; unit tests load
  classes under names no other test uses: the fixture descriptors `harness/testdata/extpath-cycle287/fixtures/pfx*.desc`
  (one per shape the lowering builds: a signal unit with inlet scalars, a mixed unit with and without a clock, control
  classes with forwarding and float inlets, list outlets of one and two atoms; no C defines them, the tests read the IR,
  the queue plan and the header) or descriptors a test writes to a temp dir.
- **The derived kinds.** Lowerability is read from the descriptor's lets (`ExtClass::kind`), not from a class list: a class
  with a signal let is a unit (the signal seam, 2.5); one with no signal let is a control class (the queue calls it, 2.6);
  a unit is also a call target (mixed) when it has a clock or when every outlet is a message one (at least one), so that
  what it sends reaches the patch only as messages (`avg~`, `peakamp~`). A class that sends from `perform`, or that has a
  clock and a signal outlet, is not lowered: its load is an error. `externals/descriptors/` holds the embedded descriptors
  byte for byte, and they derive `bob~` and `lrshift~` units and `choice` a control class (a unit test,
  `extpath_cycle287_tests.rs`). No reader uses a class list: every one asks the descriptor (`ExtClass::is_unit`,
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
  `harness/testdata/extpath-cycle287/descriptors/loop~.desc`, written by `ext_descgen.py --class 'loop~' --setup
  loop_tilde_setup --src externals/src/pd/loop~.c` (`test_ext_descgen.py` checks it byte for byte). The 12 `p301` patches
  of the suite's `tests/cases/extpath.mk` (`tests/patches/extpath/`) render it bit for bit as libpd does (`exact`) with a
  line-exact trace in both pd modes.
- **Not done.** A message that calls a method of a unit with signal outlets (`loop~`'s `set` and `bang`) is refused as for
  every unit (only a float, the inlet's scalar, is lowered; 2.5): the mixed path treats every outlet of its class as a
  message one, so it does not serve such a class. `dev queue-diag` does not take `--ext-path`.
- **The cyclone repo.** The cyclone externals also live in their own repository, `pdlang-cyclone` (a third loop repo beside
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

**Deviation rows** (`docs/DESIGN-compat.md`; `PDLANG_DEVIATIONS`, `pdparse.rs:280`, gates those that are pdlang-mode only; one
Worker per cycle owns the file):

1. **K4: host messages at the tick start** in a patch with a signal external (a unit): the existing `sample-clock` row's
   "Block units" sentence applies unchanged (libpd mode does this anyway). A patch whose externals have **no signal let**
   (`choice`) has no unit, no cut, and keeps K4's sample-accurate delivery: the charter's wording (every patch using an external)
   is wider than the mechanism needs; the Curator may keep the wide wording (a patch with any external takes tick-start
   delivery, one rule, simpler to test) or narrow it (section 6, E2). Recommendation: narrow.
2. `ext-heap-cap` (K8): a message-time allocation beyond `heap_msg` is dropped with one post; Pd's allocation never fails.
3. `ext-outlet-shape`: an emission of a shape the descriptor did not declare is dropped with one post.
4. `ext-perform-out`: a message an external emits from `perform` is delivered at the next tick start.
5. `ext-no-reentry`: a feedback path from an external's outlet to its own inlet through control objects is refused at compile time
   (Pd recurses to its stack limit).
6. `ext-post`: `post` / `pd_error` text goes to the print hook as a console line; compared by value like every console post (D116).

**What a patch with an external cannot do.** Use it in `-fcompat=hvcc`; create or load an external at run time; use a class the
selection rule refuses (GUI, files, threads, named state, proxy inlets, `malloc`, wall clock); send a run-time symbol or a list
of run-time length into a method (K8: `QUEUE_SYMID_REFUSAL`, `qsim.rs:1238`; symbol and `anything` shapes come in a later DE10.. batch);
put a signal external in a `switch~` or reblocked canvas (refused by name until the region unit exists); feed it a multichannel
signal (pdlang's signals are mono: one channel); run two ctxs of the patch concurrently on two threads (the shim's current-ctx
pointer); expect the external's `getbytes` to fail; expect `post` ordering relative to `[print]` beyond the queue's own order;
supply an external of its own (arbitrary externals remain out of scope: a descriptor the generator wrote and the Curator
committed is the only entry).

**Constraints inherited:** K8 (one host-allocated ctx, no internal allocation; caps where Pd is unbounded); `n % 64 == 0` per
`pdlang_process` call for a patch with a signal external until BT6's staging; DSP-loop check and `delread~`-pair refusal
(`lower/delay/unit_pairs.rs`) apply to external units; C4 (no fast-math in pdlang's output; the external's C is compiled without it).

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

Sizes are the spike's estimate in tool calls (none measured). Each task: one topic, at most five Definition-of-Done items, the
Pd rule or source it implements, the files it owns (`plan_files_check.sh`: every file named as existing exists, every file named
"new" does not; the `unit_class(` callers and the nine `QStmt` files are the `git grep` lists of 2.5 and 2.6). Every task runs
`python3 harness/check_layers.py` and `gate worker`; a codegen task also `tests`, `plibpd-gate`
and an irdiff of the default rows in all three modes, **0 differing rows** (a patch without an external emits today's IR).

**DE1 (~130): the shim, the generator, the five descriptors, the vendored sources.** Tooling only: no compiler file.
Pd rule: `src/m_class.c:534` (`class_new`), `:1001-1198` (`pd_typedmess`'s marshalling), `src/m_obj.c:58-90,547-570` (lets),
`src/m_sched.c:60-125` (clocks). Owned (all new, `ls` checked absent): `externals/shim/pdshim.c`, `externals/include/m_pd.h`,
`externals/src/**`, `externals/descriptors/*.desc`, `externals/PROVENANCE`, `harness/ext_descgen.py`, `harness/ext_descgen_driver.c`,
`harness/test_ext_descgen.py`. DoD: (1) the shim compiles with the image's clang for native, wasm32 and thumbv7em; (2) the
generator emits the five descriptors and `ext_descgen.py --check` finds them equal to libpd's lets (`pd_classes.c` with the cyclone
setups); (3) a host test runs `avg~` (tick, `bang`), `peakamp~` (clock), `choice` (`add`, list, a full heap -> dropped, one post), `bob~`
and `lrshift~` (perform vs the same C compiled by `cc` directly) through the shim; (4) a tampered descriptor and a variadic probe
(a synthetic class) are refused; (5) `gate worker`. Parallel-safe with BT3 (no shared file) and with DE2.

*Built (cycle 247).* `externals/shim/pdshim.c` is 990 lines (881 of code); the five classes call no `m_pd.h` name the table of
1.3 does not list. Host entry points (`pdlang_ext_*`): `reset`, `hooks` (print and outlet callbacks), `setup`, `find_class`,
`new` (with the compiled-against let kinds; a difference leaves the instance inert), `dsp`, `perform`, `method_index`, `call`,
`send` (a message to an inlet), `set_time` / `clock_pending` / `clock_fire` / `run_clocks`, `failed`, `inert`, and under
`-DPDSHIM_DESCRIBE` `describe`. Differences from the sketch above: the refusal of a class is read from `nm -u` of its object
(a symbol neither the shim nor the allowed libc / libm defines: `malloc` links natively, so a link error cannot name it); the
heap holds only what the external allocates (the object struct and the let records are fixed pools), so `heap_ctor` of the five is
`const 0` (`choice`: `const 16`, `getbytes(0)` is one 16-byte unit); a refused allocation leaves the call by `longjmp`, so wasm32
needs `-mllvm -wasm-enable-sjlj -mexception-handling` and an engine with exception handling (the shim then also references
`__wasm_setjmp`, `__wasm_longjmp`, `__c_longjmp`): settled in 2.9 (the new-form flag and `-lsetjmp`).

**DE2 (~80): front end and descriptor table.** `control/ext.rs` (new: parse, validate, size rules), the class names into the
known-class path (`pdtree.rs:1266` `user_classes`, `is_known_class`), let shapes from descriptors, `Request` field and its
literals (`compile.rs:54`, `driver/mod.rs`, `pdlang-driver/src/lib.rs`), a refusal text for a creation argument no rule covers,
hvcc mode unchanged. Owned: `crates/pdlang-control/src/control/ext.rs` (new), `control.rs` (the `mod`), `classes.rs`,
`crates/pdlang-front/src/pdtree.rs`, `crates/pdlang-codegen/src/compile.rs`, `crates/pdlang-driver/src/driver/mod.rs`,
`crates/pdlang-driver/src/lib.rs`, tests. DoD: (1) a patch naming an admitted class is known in pd modes and unknown in hvcc mode,
text unchanged for every other refusal; (2) let counts and kinds of the five come from the descriptors; (3) the size-rule
evaluator and its refusals have unit tests; (4) no `lower` / `inkwell` use in the control crate (`check_layers.py`); (5) `gate worker`.
Parallel-safe with DE1.

*Built (cycle 248).* `control/ext.rs` embeds the five committed descriptors (`include_str!`), parses and validates them once, and
offers `ext_class(name)` and `ext_class_names()`. A refusal names the class and the key: a missing, repeated or unknown key, a
malformed let / method / size-rule / creation token, a `pd` line other than `0.56-5 f009fd8d shim 1`, `alloc_in_perform yes`,
`variadic` other than `none`. A class holds its setup symbol, creation types, lets (`Let::Signal`, `Let::Control(selector or
type)`), method names, object size, `heap_ctor` rule, `heap_msg`, clocks and `emits_from_perform`; `SizeRule::eval` refuses a
missing, symbol, negative or non-finite argument and a size outside `0..=u32::MAX`; `ExtClass::check_creation` is Pd's
`pd_typedmess` marshalling (`src/m_class.c` at f009fd8d). Differences from the sketch above: (1) no `Request` field and no change
to `compile.rs` or `lib.rs`: the table is static, so the driver asks `ext_class_names()` directly (a flag for user-supplied
descriptors is a later task); (2) the names do not join `user_classes`: that list also feeds `signal_into_control`, which skips
the built-ins a user class shadows, so the driver instead drops the descriptor classes from `class_diagnostics` when the mode
follows Pd, leaving `unknown_classes` and `signal_into_control` untouched and `pdtree.rs` unchanged; (3) in the lowering
(`classes.rs`) only `avg~` and `peakamp~`, the two descriptor classes vanilla Pd does not have, get the new refusal (`class
`avg~` is the C external described by externals/descriptors/avg~.desc (setup ...); pdlang does not lower externals yet`, or the
creation check's text first); `bob~`, `choice` and `lrshift~` were known classes and keep theirs; (4) **too many creation
arguments are not refused**: `pd_typedmess` loops over the types only and never compares `argc` afterwards, so `[peakamp~ 1 2]` is
created and the `2` dropped (the shim marshals the same way); `check_creation` returns the number of dropped atoms. Only a
float given for a symbol type (other than the unfilled-`$` 0), a symbol for a float type, or a missing `A_FLOAT` / `A_SYMBOL`
argument makes Pd post `bad arguments for message '<class>' to object 'objectmaker'` and not create the box. `choice` with no
argument is accepted (`A_DEFFLOAT` is 0). Nothing is lowered and no IR changes.

**DE3 (~150): the signal seam: `UnitBody::External`, init, `dsp`, `perform`.** Needs **BT3 landed** (it edits `unit_class`'s
arms, `delay.rs`, `resolve.rs`) and DE1, DE2. Pd rule: `src/d_ugen.c` `dsp_add`, `ugen_done_graph` order (as `delay.rs` already
models), `src/m_class.c:819-841`. Owned: `lower/unit.rs`, `lower/unit/ext.rs` (new), `lower/build.rs`, `lower/delay.rs`,
`lower/resolve.rs`, `lower/rt.rs`, `lower/abi.rs`, `lower/signal.rs`, `lower.rs` (the `mod`), `docs/STATE-ABI.md`
(`ext<K>_*` blocks), `control/params.rs` (`pd_sigctl_src`). DoD: (1) `lrshift~` and `bob~` lower in pd modes; a render equals the
shim-hosted run of the same C on the same input (>= 120 dB; expected inf); (2) a sink unit with no signal outlet is called every
tick; (3) a patch with no external emits byte-identical IR (irdiff 0 rows, three modes); (4) the let-shape mismatch check (1.4 c)
fails an inert instance, tested; (5) `gate worker` + the legs above.

**DE4 (~110): the `externals-pd` leg, the oracle, signal probes.** Needs DE3. Owned: `ci/run.sh` (the leg and its header),
`harness/plibpd.py` (`build_driver`: the setup hook and sources), `harness/pd_io_driver.c` (the `PDLANG_EXT_SETUPS` hook),
`harness/testdata/externals-<topic>/probes/**`, `harness/baselines/externals-pd-libpd.txt`, `externals-pd-pdlang.txt` (all new
except the first three), `docs/DESIGN-compat.md` (the `ext-*` rows, the one owner of the file this cycle), `docs/STATUS.md`,
`docs/OBJECTS.md` (regenerated). DoD: (1) leg `externals-pd`: every row audible, >= 90 dB vs libpd, not below its held dB, trace
by value, >= 8 rows per prefix; (2) `lrshift~` (shift 0, 1, 16, 63, 64, 100, -5, -64) and `bob~` (constant cutoff, swept cutoff,
`saturation`, `oversample`, `clear`, `print`, a host message, two in series) rows pass in both pd modes; (3) a tampered-descriptor
negative row fails; (4) the leg is in `full` after `tests`; (5) `gate worker` + `bash ci/gate.sh quick`.

*Built (cycle 251).* Leg `externals-pd` holds 13 `bob~` rows (prefix `p252`) beside the 12 `lrshift~` rows: `noise~` / `phasor~`
through cutoff and resonance floats (resonance 0, 0.5, 3.9; cutoff 0, 0.3, 100000), a swept cutoff (`phasor~`) and resonance
(`line~`), two in series, after `lrshift~`, no inlet connected, signals into all three inlets, a host message and a `[pd sub]`
sub-patch, `bob~ 1`. Each is inf dB vs libpd running the real `bob~` in libpd and pdlang mode with a line-exact trace. The
class's C on the pdlang side is built with libpd.a's own flags (`-O3 -ffast-math`, `ext_link_objects` in `harness/plibpd.py`,
for a class whose `<class>_setup` libpd.a defines): an IEEE build of the same source differs in the last bits of its
double-precision solver (160-186 dB on most rows, 11.8 dB at cutoff 100000). `bob~`'s methods (`saturation`, `oversample`,
`clear`, `print`, `error`) wait for DE5.

*Built (cycle 252).* Leg `externals-pd` holds 16 rows of prefix `p254` for the five cyclone classes `atodb~`, `dbtoa~`, `delta~`,
`phasewrap~`, `trunc~`, judged against libpd running the real cyclone C (41 rows in all). The image's libpd does not define them
(`nm` finds only `bob~` and `lrshift~`), so the leg links their C into the oracle driver through `PDLANG_EXT_SETUPS`, which
`ci/run.sh externals_pd_setups` computes from each class's descriptor (`setup` symbol, vendored file of the `library` line). The C
is built with the same flags on both sides (IEEE `-O2`, `EXT_LINKED_FLAGS` in `harness/plibpd.py`): a fast-math build folds
`atodb~`'s NaN into the -999 floor, and the rows with negative samples (24054 NaN samples in `p254b`) must show the NaN. A class
libpd.a defines keeps libpd.a's own flags on the pdlang side. Rows: `atodb~` of a positive `phasor~` and of an `osc~`; `dbtoa~` of
a `phasor~` over -60..60 dB and of a `sig~` constant (the class has no float method in Pd: a float into its inlet is Pd's error
`no method for 'float'`, which pdlang does not post); `delta~` of a `phasor~`, `noise~` and an `osc~` across block edges;
`phasewrap~` over +-7 with and without an argument and over +-1e6; `trunc~` with and without an argument; the three in series,
`trunc~` after `lrshift~ 5`, a host message and a `[pd sub]`. Each is inf dB with a line-exact trace in libpd and pdlang mode.

*Built (cycle 253).* Leg `externals-pd` holds 47 rows of prefix `p256` for the ten third-batch cyclone classes `maximum~`, `minimum~`,
`rdiv~`, `rminus~`, `modulo~`, `Pow~`, `downsamp~`, `Clip~`, `thresh~`, `degrade~` (88 rows in all), judged against libpd running the
real cyclone C in both pd modes: every row inf dB with a line-exact trace. None of the ten is defined by the image's libpd (`nm`), so
the leg links their C into the oracle driver through `PDLANG_EXT_SETUPS` as for the first batch. The setups of `Clip~`, `Pow~`,
`maximum~` and `minimum~` post six deprecation errors; `harness/pd_io_driver.c` drops the console posts made while the
`PDLANG_EXT_SETUPS` calls run (a class's setup is not a patch's behaviour and pdlang runs none), and posts made later, by object
creation, a method or the DSP, stay in the trace (with the window off, `PDLANG_KEEP_SETUP_POSTS=1`, 28 rows of the leg fail by those
lines). The rows cover each class's creation argument alone, no argument, a signal over it, a `[loadbang]` float and a mid-run host
float into an inlet, `noise~` sources, a divisor / modulus of 0, `Pow~` with a negative base, `downsamp~ 0` and 1000, `degrade~` at 1
and 32 bits, `Clip~` with reversed bounds, a chain, a unit after `lrshift~ 5`, a host message and a `[pd sub]`. A float message into
the MAIN inlet of a class without `CLASS_MAINSIGNALIN` (the five first-batch classes and eight of the ten) is a constant input in
pdlang, while Pd posts `no method for 'float'` and drops it, so the wet channel differs: `docs/DESIGN-compat.md` `float-main-inlet`.

*Built (cycle 254).* Leg `externals-pd` holds 21 rows of prefix `p258` for `zerox~`, the class with two signal outlets (109 rows in
all), judged against libpd running the real cyclone C in both pd modes: every row inf dB with a line-exact trace. The image's libpd
does not define `zerox_tilde_setup` (`nm`), so the leg links the class's C through `PDLANG_EXT_SETUPS` as for the earlier batches.
Outlet 0 is the number of sign changes in the block, on every sample of it; outlet 1 is the creation argument's volume (1 when it is
absent or 0, a negative volume a negative marker) on the sample of each sign change and 0 elsewhere. A sample is negative when it is
below 0, and the sign before the first sample is "not negative", so a first sample below 0 is a sign change. Each outlet is observed
alone on `dac~`'s right (the dry source on its left): outlet 1 in 12 rows, outlet 0 in 5; both outlets in two rows with no dry
channel (outlet 0 left, outlet 1 right: `p258l`, and `p258u` through a `[pd sub]` with two `outlet~`) and in two rows summed on
the right with a dry source (`p258o`, `p258p`). The rows cover an `osc~` and a `noise~` with no
argument, 0.5, -2 and 0; a `phasor~` minus 0.5 (a sign change on the first sample); a `phasor~` that stays positive and a `sig~ 0`
(no sign change, the wet outlets stay 0); `zerox~` after `delta~`, before `trunc~` (the marker -2.6 truncated to -2) and after
`lrshift~ 5`; a host message driving the source's frequency. No row sends a float into the inlet (`float-main-inlet`) or a `set`
message (the lowering refuses a message other than a float into a lowered class's inlet).

**DE5 (~150): the control seam and `choice`.** Needs DE3 (the block layout) and DE4 (the leg). Pd rule: `src/m_class.c:298-390`
(default methods), `src/m_obj.c:601-610` (`outlet_float` depth first). Owned: `control/queue.rs`, `qsim.rs`, `build_queue.rs`,
`bounds.rs`, `range.rs`, `t4.rs`, `text.rs`, `control/ext_q.rs` (new), `control.rs`, `lower/queue_gen.rs`, `lower/queue_init.rs`,
`lower/queue_gen/ext.rs` (new), `lower/build.rs`, `mtabrange_cycle159_tests.rs` (the new arm). First step: read `bq_passes` and
make the arm visible to pass 0 (1.2). DoD: (1) `QStmt::ExtCall`, `QExt`, `QTarget::ext_clock` as 2.6; every `match` on `QStmt`
handles it; (2) `choice`: `add`, list, `clear`, `print`, the heap cap row; >= 8 rows in the leg; (3) a downstream with a `[delay]`
and two outlets keeps Pd's depth-first order (a probe with `[print]` in both orders); (4) re-entrancy refused by name; (5) the
three-mode irdiff of the default rows has 0 differing rows and `fmpd-gate` passes (a queue change).

*Built (cycle 255).* `choice` lowers in libpd and pdlang mode through the control seam (hvcc mode keeps refusing it as an
unknown class, byte for byte). Differences from the sketch above: (1) `QStmt::ExtCall { inst, method, args, arms }` carries the
downstream of each connected outlet as `arms` (`QExtArm { outlet, nfloats, param, body }`, the sent float bound to the local
`param`) instead of pointing at a shared `QProc`: the answer to U2. A walker of a dispatch body sees what the external's
outlets reach exactly as it sees an `If` arm, so the pending-slot count (`pend_walk_cap`, `sched_count`, the flush check)
counts a `[delay]` behind `choice`; the first test (`ext_q_tests.rs` `a_delay_after_the_external_is_bounded_and_runs`) has
the `Sched` only in the arm. The timing rules (Rule I / T / T4, `pipebound`) do not walk arms: `bounds::ext_arm_refusal` refuses
a plan whose arm writes a cell or enqueues when one of them is consulted. Each arm is assumed to
run at most once per call (`choice` sends one float per call); a class that sends more per call needs a count in its
descriptor. `QueuePlan::exts` holds the boxes in box order (`QExt`: class, setup, constant creation floats, the let kinds and
the heap bytes `heap_ctor + heap_msg`); `QTarget::ext_clock` is DE7's and is not there. (2) The reference machine takes an
`ExtHost` (`QueuePlan::run_ext`) that answers a call with the messages the external sends out, so a unit test runs a
scripted external with no C. (3) Resolution of the method is `ext_q.rs` `resolve_ext_msg`: the shim's method index (0-4 the
slots, `5 + i` the table), Pd's `pd_defaultbang` / `pd_defaultfloat` / `pd_defaultlist` rules (`choice`: a bang is the empty
list, a float a one-atom list); a symbol, an unknown selector or a run-time symbol is refused naming the class. A message
reaching the instance again from its own outlet is refused (`ext-no-reentry`): the arms are generated with the instance
marked busy. (4) The IR: a call is `pdlang_ext_call_f(frame, outf, post, inst, method, argc, floats)` (the shim names no
`t_atom` layout in the IR); `outf` and `post` are internal functions (`pdlang_q_xo<n>` per call site, `pdlang_q_xpost` per
module) that read the frame (`base`, `pctx`, `ts`) and run the arm or hand the line to `pdlang_host_print` as a print
labelled `pdlang_post` (`ext-post`). `pdlang_init` makes the instances (`unit/ext.rs` `emit_ctl_init`): `pdlang_ext_start`,
`pdlang_ext_set_heap` (the sum of the instances' `heap_ctor + heap_msg`), `pdlang_ext_setup` per class, `pdlang_ext_new_floats`
per box; a patch that also holds a signal external is refused by name. A patch with no external emits today's IR. (5) The
shim gained `pdlang_ext_call_f`, `pdlang_ext_set_heap` and an in-place `resizebytes` (a growth takes the free chunk after the
block, so `choice`'s 372 templates fit the 16400 bytes it is given; the old copy needed the old block and the new one at
once, and 126 fitted). Evidence: `p259` holds 15 rows of the compliance suite (`tests/cases/externals.mk`), each exact vs libpd running the real `choice`
with a line-exact trace in both pd modes: three `add`s (one short list), lists from `[loadbang]` steps, no template, `clear`,
`print`, `choice 1` and the same list repeated, two boxes, a bang and floats (the default rules), a `[metro]` counter through
`[t f f f]` / `[pack]` and through a message box, the outlet into two `[print]`s in both connection orders, the same with a
`[del 12]` and a `[del 30]` chain between them in both orders (Pd's depth-first order), and host floats into the inlet (they
arrive at host block starts, tick starts, so both modes agree). The heap cap is the row `p259z_heap_cap` there, its
audio exact and its trace not checked (pdlang posts the drop, Pd has no cap: `docs/DESIGN-compat.md` `ext-heap-cap`).

**DE6 (~110): a mixed external and perform-context emission: `avg~`.** Needs DE5. Owned: `lower/unit/ext.rs`,
`lower/queue_gen/ext.rs`, `lower/queue_init.rs`, `control/ext_q.rs`, probes, baselines. DoD: (1) `avg~` and a `[metro]` driven
`bang`, the outlet's downstream in the queue, rows >= 8; (2) `ext-perform-out` (`sched_out`, the node cap and the overflow post)
with a synthetic class; (3) the shim's `PERFORM` / `METHOD` frame modes tested; (4) irdiff 0; (5) `gate worker`.

*Built (cycle 256).* `avg~` lowers in libpd and pdlang mode, the first mixed external (a signal inlet no tree reads, a float
outlet a `bang` fires); hvcc mode keeps refusing it as an unknown class, byte for byte. Only the `bang` method is built:
`avg~` emits from `bang` alone, so nothing here is `emits_from_perform`, `sched_out` or a clock (all DE7's). Differences from
the sketch: (1) **One numbering.** The instance number of an external box is its position among every external box of the
patch in node order (`control::ext_boxes`, the control crate's; `QueuePlan::exts` holds them all, unit-only boxes too, and
`QStmt::ExtCall::inst`, `UnitInst::ext_inst` and the init sequence read it). `emit_init` (`lower/unit/ext.rs`) is the one init:
`start`, `set_heap` only when the patch holds a control class, `setup` per class, `new_floats` per box, then `dsp` per unit;
the refusal of a patch with a signal and a control external is gone. A unit box whose outlets nothing reads is created and
has no `dsp` or `perform`. (2) **The sink unit.** A unit class with no signal outlet is interned by `bgm_feedback_close`
(`lower/build.rs`) as a unit whatever reads it, so `build_plan` instantiates it, feeds its inlet in its level's segment (the
zero vector when nothing is connected) and calls it once per tick; a segment that holds an external is called in
`delay::pd_dsp_order` (a sink that no tree orders would otherwise follow the resolver's order). A patch whose only unit is the
sink builds the cut tick; `osc~ -> avg~` with no `dac~` is refused as any patch with no `dac~` and no print is
(`avg~ -> [print]` builds). (3) **A box that is a unit and a call target.** `avg~` joins `PD_LOWERED_EXTERNALS` (19) and
`PD_LOWERED_MIXED_EXTERNALS`; `ext_q.rs` `is_pd_ext_box` is true for it, the queue is built only when a message edge reaches it
(`is_pd_ext_target`), and `ext_unit_inlets` leaves a bang (a `loadbang`, `metro`, `del`, `t b`, a `bang` message box) and a
message of a type the build cannot know (`[r x]`) as an edge into the box, a call of its method (a float that arrives
there at run time is dropped, as Pd drops it, minus the post), and turns a provable float (a number in a message box, a
number box) into the inlet's constant signal as for any unit; another provable message (a symbol) is refused naming the
class. The resolver drops the call edges from the signal inlet's fan-in, and `pd_ctl_outlet` / `ctl_outlet` / the `sig~`
source check know the outlet is a message. (4) **Order in a tick.** Pd runs the
clocks and messages due in a tick before its DSP, so a bang answers with the blocks before it; the queue's tick-start run
before the unit call gives the same trace (`p260a` .. `p260p`, the bang 15 ticks in, in the same tick as another, on a fresh
instance and with the blocks since the last bang). (5) **A float into the signal inlet** is the unit rule (a constant
signal); Pd posts `no method for 'float'` and drops it (probe in the evidence of cycle 256: libpd answers 0, pdlang 0.5), so
`avg~` is in `docs/DESIGN-compat.md` `float-main-inlet`'s class list and no row sends one. What DE7 still needs: `clock_delay`
and the perform-context `outlet_*` (`peakamp~`), `QTarget::ext_clock`, the `sched_out` entry and its node cap. The sentence of
`docs/EXTERNALS.md` that names the lowered classes is DE9f's (generated).

**DE7 (~100): clocks: `peakamp~`.** Needs DE6. Pd rule: `src/m_sched.c:71-123`, `:365-388`; precedent `build_pd_tabpdone_kernel`.
DoD: (1) `clock_delay` from method and perform context, `clock_unset`, one node per clock; (2) `peakamp~ 0`, `10`, `100`, the `ft1`
inlet, `bang`: rows >= 8, trace by value; (3) a clock firing in the same tick as a host message orders as Pd (a probe); (4) irdiff
0; (5) `gate worker`.

*Built (cycle 257).* `peakamp~` lowers in libpd and pdlang mode, the first external with a clock (hvcc mode keeps refusing it
as an unknown class, byte for byte); nothing described and embedded is left refused, so the "known, not lowered" branch of the
class check (`ext_not_lowered`) is gone and a described class whose descriptor is not embedded (`click~`) is an unknown class
like any other. **The clock path.** A clock is one state cell, one dispatch target and two queue nodes of capacity per
`clock_new` (`QueuePlan::ext_clocks`, `QExtClock { inst, clock, cell, target }`; the cell holds the pending node's index plus
one). The target's body is `QStmt::ExtCall` with the method `EXT_CLOCK_METHOD + clock`, whose arms are what the callback sends
out of an outlet, so every walker of a body (the delay bound, the cell analyses, the size count) sees the downstream as it
does a method's; the IR runs it as `pdlang_ext_clock_fire_f`. The shim only records what the external did to its clocks;
**the module reads it**, after every `pdlang_ext_perform` of an instance with clocks (at Pd's tick end `A`, the queue's
`QP_A`) and after every call or firing of one (at the dispatched node's time `QP_CUR`): `pdlang_ext_clock_take(inst, n)` says
untouched, unset, or the delay in Pd time units, and `ext_clock_sync` (`lower/queue_gen/ext.rs`) takes the clock's pending
node off the list (`pdlang_q_unlink`) and queues a new one with `pdlang_q_ins` at `time + delay`: Pd's `clock_set` and
`clock_unset`, one function for both contexts. The alternative, an entry in the callback table that `perform` calls to insert
the node itself, would hand the shim the queue's base pointer and layout (which only the module knows) and could not serve
the method context with the same code; the cost of the chosen one is one `clock_take` call per clock per tick, in a patch with
a clock only (every other patch emits today's IR). `pdlang_ext_set_systime` gives the shim the same logical time before each
entry, so `clock_getlogicaltime` and `clock_delay` read Pd's. A clock a `perform` sets with delay 0 is a node at `A`: it runs
at the next tick start before that tick's signal, ordered by time and then insertion among the other due nodes. Differences
from the sketch of 2.7: (1) no `emits_from_perform`, `sched_out` or perform-time outlet slot was built: `peakamp~`'s `perform`
sends nothing, it only sets the clock, and no other embedded descriptor says `emits_from_perform yes`; (2) the method context
is built, not refused (it is the same `ext_clock_sync` after an `ExtCall`), and tested on the reference machine with a scripted
class (`QueuePlan::run_ext_ticks`, `ExtHost::{perform, clock_ops}`, `ext_q_tests.rs`: a `perform`-set clock fires at the next
tick start before the unit's call, a second delay replaces the pending node, `clock_unset` removes it, a callback may set its
own clock, a method may set a clock from its node's time), but no embedded class sets a clock from a method, so the IR of that
path has run only as the no-op after `ft1`; (3) the node count is two per clock, not one: the running node stays the head of
the list while its callback sets the clock again. (4) **A host message at a clock's tick start.** Pd runs it before the
clock: `pdlang_q_ins_host`'s rule of `bang~` (a host message goes before the equal-time nodes a signal-side clock queued) now
holds in a patch with an external clock too. `p261p` (a host bang at the tick start where `peakamp~ 1` has its clock due)
cannot tell the orders apart, both print the peak and then 0; `p261r` (a host `ft1` there: the callback leaves `x_nleft =
x_nwait - x_precount` from the new wait only if the message ran first) did differ before the extension (`@61.333 pk:
0.999375` in libpd against `@33.333 pk: 0.995625`) and is line-exact after it. (5) **`ft1`** is the second inlet's forwarded
float (the descriptor's `c:ft1` inlet, `Let::Control(Some("ft1"))`): a float, or a list taken as its first float as `pd_typedmess` drops the
rest, calls method `ft1`; a bang into it is dropped (Pd's `inlet_wrong` posts, pdlang does not); a symbol is refused. A
`peakamp~` is a queue target only when a message edge reaches it or its outlet is connected (the clock's callback has
somewhere to send), so `osc~ -> peakamp~` alone is a unit with no queue. Evidence: leg `externals-pd`, 18 rows of prefix `p261`
inf dB vs libpd running the real `peakamp~` with a line-exact trace in both pd modes: a `[metro]` bang on a ramp of `peakamp~
0`, waits 10, 100, 1 (a clock every tick) and 7.3 (no multiple of a block), a negative source, `ft1` from message boxes and from
the host, a bang between two clock outputs, a source that stops, two boxes, the outlet into two prints in both orders and
behind `[del]` chains in both orders, beside `avg~` and `choice`, a host bang and a host `ft1` at a clock's tick start. A
float into the signal inlet is Pd's `no method for 'float'` (probe: `.10km/evidence/cycle257-worker1-do2isxv9/peakamp-float-probe/`)
and is in `docs/DESIGN-compat.md` `float-main-inlet`; no row sends one. **What DE8 still needs:** the clock entries take and
return a `double` (`set_systime`, `clock_take`), which the IR converts from the queue's i64 sample-clock units in pdlang mode:
a Cortex-M4 has no double hardware, so DE8 may want an integer pair; the perform-context `outlet_*` (`sched_out`) is still
unbuilt for a class that needs it; the `touched` flag of the shim's clock record is the one change to `pdshim.c`'s state
(`harness/ext_descgen_driver.c` is unchanged).

**DE8 (~80): wasm32, thumbv7em, the header, the OWL emit-and-link.** Needs DE6 (`avg~` has no clock or libm). Owned:
`externals/build.sh` (new), `crates/pdlang-driver/src/driver/header.rs`, `examples/host-c/build.sh`, `docs/USER-GUIDE.md`,
`docs/CLI.md`, `docs/TOOLCHAIN.md`. DoD: (1) `externals/build.sh native|wasm32|arm` builds the library from the vendored sources;
(2) `avg~` and `lrshift~` patches render on wasm32 (wasmtime) with the native result bit for bit; (3) an `avg~` patch links for
thumbv7em with the OWL toolchain (`arm links` leg) and its size is recorded in `docs/OWL-PROFILING.md`'s way; the operator runs
the device (D16); (4) `-emit-header` lists the externals; (5) `gate worker`.

**DE9 (~100): DEL8b tooling and the tier-1 descriptors.** Parallel-safe with DE6 and DE7 (new files only). Owned:
`harness/ext_census.py` (new: `coverage.py`, `rule.py`, `tiers.py` made one tool with a self-test, its counts compared to a
committed table), `externals/descriptors/**`, the vendored cyclone sources, `docs/EXTERNALS.md` (new: the admitted and refused
lists with diagnostics). DoD: (1) the commands of 1.8 reproduce 201 / 124 admitted / 70 refused / 7 unmapped from the committed tool;
(2) the generator describes a first batch of up to 12 classes of tier 1 (no clock, no allocation) or names why not; (3) refused
classes get the diagnostic of their category; (4) the licence texts are kept; (5) `gate worker`.

**DE10..DEn (~100 each): DEL8b batches.** Each lowers at most 12 admitted classes in an order driven by tier (1.8), with >= 8
probes per prefix, a held dB each, and the diagnostics of the refused neighbours. Not scheduled in detail: the first batch fixes
the per-class effort.

*Built (cycle 251).* The first cyclone batch lowers through the signal seam in libpd and pdlang mode: `atodb~`, `dbtoa~`,
`delta~`, `phasewrap~`, `trunc~` (one signal inlet and outlet each, `heap_ctor const 0`, no clock; `delta~` keeps its last sample
across ticks). Wiring: the five descriptors are embedded in `control/ext.rs` (ten in all) and the classes are in
`PD_LOWERED_EXTERNALS` (`control/classes.rs`), the one list `lower/unit/ext.rs` and the control layer's class check read;
nothing else names a class. The descriptor validator accepts `A_GIMME` as a creation type (alone: `phasewrap~`), for which
`check_creation` accepts every atom and drops none; a class with no creation type drops them all (`trunc~ 3`). hvcc mode keeps
the five as unknown classes with the text it printed before. Evidence is the shim-hosted C (`cyclone-ext`'s signal check, rows `p253_*`: ramps,
`osc~`, noise, float constants, the C's clamps, series, two classes in one patch; a negative sample into `atodb~` is a NaN in
the C and in the unit alike, so the comparison counts a sample that is NaN in both as equal), not libpd: the `externals-pd` rows
against libpd running the real cyclone C are the next task. A non-float message into an inlet is refused naming the class. Name
resolution: the five are not Pd's own classes, so a `<class>.pd` on `-I` is inlined in place of the C class (the loader's order
for every non-vanilla name; a vanilla class such as `lrshift~` is never inlined). A unit inside a `[pd sub]` is checked for
its calls by a unit test and for its audio by the cyclone repository's suite rows against libpd running the C
(`p256zu_subpatch`, `degrade~` in a sub-patch; the family `docs/DESIGN-suite-legs.md` 7.5 step 15 describes).

*Built (cycle 252).* A creation argument a class gives a signal inlet as its scalar is recorded and lowered (DE10b), and ten more
cyclone classes lower in libpd and pdlang mode (17 in all): `maximum~ minimum~ rdiv~ rminus~ modulo~ Pow~ downsamp~ Clip~ thresh~
degrade~`. Mechanism: the shim keeps the float a signal inlet receives (`inlet_recv`, `pdshim.c`) and its description prints it;
`ext_descgen.py` derives the descriptor's optional `inlet_scalars` line from the constructor's own runs (1.4: `1=arg0:0` for
`maximum~`, `1=arg0:1 2=arg1:24` for `degrade~`, whose defaults are not 0, `1=arg0:1:min1` for `downsamp~`, whose constructor keeps
the factor at 1 or more); `control/ext.rs` validates it (an inlet past the lets, a control inlet, an argument past the creation
types or not a float, a repeated inlet, a malformed or non-finite number: one unit test each); `ext_unit_inlets`
(`lower/unit/ext.rs`) gives an inlet nothing reaches a constant `sig~` of its scalar when that is not 0, and starts the `sig~` a
float message drives at it, so a signal or a float that arrives replaces it (2.4). The module calls the shim for nothing new. The
host driver (`ext_descgen_driver.c`, `ext_descgen.py`'s) starts an unconnected signal inlet at the scalar the shim kept, so a
shim-hosted run of the C is given the same argument. Evidence is the shim-hosted C (`cyclone-ext`'s signal check, rows `p255_*`: 21 rows per mode, each inf dB: the
argument alone, none, a signal into the second inlet over the argument, a float message over it, two classes in series, a
class's own clamp or default, an unconnected main inlet), not libpd: the `externals-pd` rows against libpd running the real cyclone
C are the next task. A symbol creation argument is still refused (`Clip~ 1 foo`); `degrade~`'s and `Clip~`'s `A_GIMME` takes
any float atoms and drops none.

*Built (cycle 253).* `zerox~` lowers in libpd and pdlang mode (18 classes in all), the first class with two signal outlets: the
unit's outputs are the descriptor's signal outlets in order, so the seam needed nothing new (`n_in`, `n_out` = 1, 2; hvcc mode keeps
refusing it as an unknown class with the text it printed before). The `set` method is a message, so it is refused naming the class
as for the other classes with methods. The shim's class and instance tables each hold 32 (`MAX_CLASSES`, `MAX_INST`; were 16): a
patch with one box of every lowered class creates 18 of each, and the 16-slot table refused the 17th class with `pdlang: class table
full`. `sizeof(struct shim)` is 231,984 bytes (was 165,552). Evidence is the shim-hosted C (`cyclone-ext`'s signal check, rows `p257_*`: both outlets of
`zerox~` with no argument, `0.5`, `-2` and `0` (the class's default volume) on `osc~` and `noise~`, a source that starts negative,
stays positive or is held at 0, `zerox~` after `delta~` and before `trunc~`, and one row with a box of every lowered class summed
into one wet inlet), not libpd: the `externals-pd` rows for the cyclone classes against libpd are a later task. The `p257_*`
probes are now rows of the cyclone repository's suite family, judged `exact` and `trace` against libpd running the C
(`docs/DESIGN-suite-legs.md` 7.5 step 15), which sums several connections into one inlet in its own DSP-sort order.

*Built (cycle 259).* Eight cyclone audio classes lower through the signal seam in libpd and pdlang mode, 28 in `PD_LOWERED_EXTERNALS`
and 29 C externals with `choice`: `onepole~ lores~ reson~ phaseshift~ deltaclip~ round~ cross~ triangle~` (every let a signal, one
signal outlet but `cross~`'s two, no clock, no allocation; each creation argument is the scalar of the inlet after the main one, the
mechanism of the cycle 252 note, so `reson~`'s Q keeps its constructor's floor of 0.01 and its gain and frequency of 0). Nothing in the
seam changed: the descriptors were embedded (`control/ext.rs`, 29 in all), the names added to `PD_LOWERED_EXTERNALS` and
`externals/build.sh`'s `CLASSES`, and the pins moved (`ext_tests.rs`, `lower/unit/ext.rs`, `driver/tests.rs`, `ci/run.sh` `extlib`'s
count of 30 objects). hvcc mode keeps refusing each as an unknown class with the text it printed before. A method of the classes
(`clear`, `hz`, `Hz`, `linear`, `radians`, `reset`, `nearest`, `lo`, `hi`) is a message, so it is refused naming the class; `round~`'s
`@nearest` and `onepole~`'s unit symbol are symbol creation arguments, refused as before. Of the eight only `triangle~` calls
`CLASS_MAINSIGNALIN` (`triangle.c` line 162); the other seven declare the main signal inlet with `class_addmethod(c, nullfn,
gensym("signal"), 0)` and are in `docs/DESIGN-compat.md` `float-main-inlet`'s class list (no row sends a float into their main
inlet). The shim's tables of 32 classes and instances hold the 29 of a patch with every class. `onepole_new` leaves its local `sym`
unset when it gets fewer than two creation arguments (`onepole.c`, the vendored source as upstream has it) and then compares it with
the unit symbols: the rows with none or one argument run in libpd's oracle, the shim-hosted C and the compiled unit alike at inf dB,
so the build's own choice of that read is the same on every side measured, but the C does not define it. Evidence: `cyclone-ext` signal rows
`p262_*` (41: 39 inf dB, and two refused method messages; at least 3 rows per class; one patch holds all 29 classes, `choice` linked
without a signal reference) against the shim-hosted C, and `externals-pd` rows `p263*` (54, at least 4 per class: the arguments, none, a
signal or a float into the other inlets, a host float mid-run, a source that stops so the filters' state carries over ticks, `cross~`
at each outlet, series, after `lrshift~ 5`, a host frequency, a `[pd sub]`) vs libpd running the real C, every row audible, inf dB in
both modes with a line-exact trace. `reson~`, `deltaclip~` and `cross~` with no argument have a silent wet channel (their defaults are
0): the dry channel keeps those rows audible. The cyclone repository's `scripts/gen_suite.py` requires every class the manifest
gives the kind `signal`, `mixed` or `control` to be created by a row (`docs/DESIGN-suite-legs.md` 7.5 step 15). All 29 classes build for native, wasm32 and thumbv7em.

*Built (cycle 261).* Nine cyclone control classes lower on the run-time queue in libpd and pdlang mode, the second batch of the
control seam after `choice`: `acos asin acosh asinh atanh cosh sinh rdiv rminus` (`PD_LOWERED_CONTROL_EXTERNALS` holds ten, 38 C
externals in all with the 28 units). Each has one float outlet and `bang` and `float` methods; the seam did not change for them
beyond two points. (1) The right inlet of `rdiv` / `rminus` is `floatinlet_new`, which the descriptor writes `c:float`: the queue
took that selector for a forwarding inlet (`peakamp~`'s `ft1`) and would have called the main `float` method with the float, so an
inlet whose selector is one of the class's own slots now forwards nothing and a message into it is refused by name with
`PD_EXT_INLET_REFUSAL`; the creation float sets it. A list of floats into `rdiv` / `rminus` is refused by name too (Pd would write
its second atom into that inlet), a list into the other seven goes to `float` with the first atom (`obj_list`), and a host
receiver into `rdiv` / `rminus` needs a `[t f]` in front (a receiver may send any message). hvcc mode keeps refusing each of the
nine (the class check's text, `class `X` is not lowered by pdlang ... ERROR_UNKNOWN_OBJECT`, which `dev queue-diag` prints; the
driver prints `unknown object class 'X'`). (2) The shim's tables are per patch, not per library, and `ext_boxes` now refuses a
patch past them at build time (`ext_q.rs` `shim_cap_refusal`): more than 32 boxes of lowered classes, more than 32 distinct
classes, or more than 64 inlets (all but each box's first, from the descriptors) or 64 outlets. The base compiled, linked and ran
33 `choice` boxes with exit 0 and the 33rd answered nothing (a run-time `pdlang: choice: no such class` post the native host did not
show, `pdlang_ext_failed()` 1). The class cap cannot fire apart from the instance cap except with 33 boxes of 33 classes (the check
runs first), and the outlet cap was not reachable with these nine: no lowered class had more than two outlets, and 32 boxes of two fill the
64 exactly (`zerox~`, `cross~`); `peak` and `trough` (three outlets) reach it. The library builds all 38 for native, wasm32 and thumbv7em (`externals/build.sh` names an object by
its source's path: `cyclone/rdiv.c` of `rdiv~` and `cyclone/control/rdiv.c` of `rdiv` shared one file name). `asinhf`, `acoshf` and
`atanhf` link on wasm32 (wasi-libc's musl) and thumbv7em (newlib); the OWL firmware's own libm is not what that link measures.
Evidence: `externals-pd` rows `p264*` (101: 11 for each of the seven function classes, 12 for `rdiv` / `rminus`, at least 10 per class:
the creation argument and a bang, none and a bang, a stream inside the domain, the edges, a bang after floats, a `[metro]` counter,
two boxes with different arguments, a series into another class, a host float mid-run, a `[pd sub]`, a list of floats, and for
`rdiv` / `rminus` an argument of 0 and the left operand held across bangs) vs libpd running the real C, every row audible and inf dB
in both modes with a line-exact trace: NaN and infinity print identically (`nan`, `inf`, `-inf`, `-0`). A row that can send a NaN
(`acos` / `asin` past +-1, `acosh` below 1 and its `bang` of a result below 1, `atanh` past +-1) gives its ears a constant instead of
the value, because pdlang's control `[max]` / `[min]` pass a NaN where Pd's send the other operand (`acos 2 -> [max -1]` is -1 in
libpd and nan in a pdlang build: a deviation of those two objects, not of the classes). `cyclone-ext` signal row `p262_zzz_control_classes` (the
ten control classes, one box each; only the dry channel is audible) is inf in both modes and the check now requires every lowered
class in a `_zz` probe within the caps, which 38 classes need two probes for. `harness/plibpd.py`'s `ext_link_objects` globbed
`externals/src/*/*.c` and so could not find the control sources under `cyclone/control/`: a one-line widening of that glob.

*Built (cycle 262).* Four more cyclone control classes lower on the run-time queue in libpd and pdlang mode: `mean accum peak
trough` (`PD_LOWERED_CONTROL_EXTERNALS` holds fourteen, 42 C externals in all with the 28 units). The seam did not change: a
float or bang method, the inlets that forward `ft1` (`accum` also `ft2`) and the messages of a class method (`set`, `clear`,
`ft1 4`), and several float outlets whose arms the shim's `outf` runs in the order the external sends. What these classes add to
the first nine is the outlet count and the order. `peak` and `trough` have three outlets and send out of outlet 2, then 1, then 0
when a float beats the value (`0`, `1`, the value: `peak.c` 21-25, also for `ft1`) and 1 out of outlet 2 and 0 out of outlet 1
when it does not; `mean` sends the count out of outlet 1 and then the mean out of outlet 0 on every call. The statement holds one
arm per connected outlet in outlet-number order; the order they run in is the external's, so the traces of the `p265` rows read
`out2: 0`, `out1: 1`, `out0: 20` for a float that beats the value and `out1: 1`, `out0: 1` for the first `mean` float, line-exact
against libpd. Messages: a list of two or more floats into `accum`, `peak` or `trough` (several inlets, no list method) is refused
by name (`PD_EXT_MSG_REFUSAL`: Pd would write the second float into the right inlet), a list of one float is a float, `mean`'s
`list` takes every atom (also none: a bang), a bang into a forwarding inlet changes nothing and a host receiver into `accum`,
`peak` or `trough` needs a `[t f]` in front, as for `rdiv`. Pd drops the arguments past a class's creation types, so `mean 5`
and `peak 3 4` build as they run. hvcc mode keeps refusing each (`unknown object class 'X'`). The outlet table of the shim is
now reachable: `peak` and `trough` take three entries, so 21 boxes of either use 63 of the 64 and the 22nd is refused at build
time (`66 C external outlets`). The library builds all 42 for native, wasm32 and thumbv7em. Evidence: `externals-pd` rows `p265*`
(62: 14 `mean`, 16 `accum`, 16 `peak`, 16 `trough`; a [print] on every outlet, so the order is in the trace) vs libpd running the
real C, every row audible and inf dB in both modes with a line-exact trace: the creation argument, none and a negative one (the
defaults are 0 for `peak` and 128 for `trough`), streams that always, never and sometimes beat the value (equal values do not:
`f > value` is false), `ft1` into inlet 1 and as a message then a bang, a bang first, a second creation atom, `accum`'s `set`,
`ft1` and `ft2` from message boxes, a `[metro]` counter into a main and into a right inlet (`[t b f]`: the float, then a bang), a
host float, a `[pd sub]` with an `outlet` per outlet, a class in series with another, two boxes of one class, `mean`'s `clear`,
lists, empty list, list then floats (no clear after a list) and an extra argument. `cyclone-ext` signal row `p262_zzz_control_classes` holds
the four, inf in both modes.

*Built (cycle 263).* A message into a `floatinlet_new` inlet of a lowered control class is a write into the object, and the
three cyclone control classes it unlocks lower: `poltocar cartopol split` (`PD_LOWERED_CONTROL_EXTERNALS` holds seventeen, 45 C
externals in all with the 28 units). The cycle 261 refusal of a message into the right inlet of `rdiv` / `rminus` is gone; the
text above stays as history. In Pd a `floatinlet_new` inlet is an object of `floatinlet_class`, whose `float` method is
`*(x->i_floatslot) = f` (`src/m_obj.c:247-250`) and whose `anything` method is `inlet_wrong` (`m_obj.c:1006-1009`): a float
writes the class's slot, no method of the class runs and nothing is sent out; a list of one float reaches the `float` method
through `pd_defaultlist` (`src/m_class.c:374`: one atom, a float, a `float` method that is not the default), so it writes too; a
`float` message with no atom is the float 0 and with several its first (`pd_typedmess`, `m_class.c:1015-1028`); a bang, a
symbol, a list of two or more atoms and every other message reach `inlet_wrong`, which posts `inlet: expected 'float' but got
...` and changes nothing. The queue does the same. (1) *Seam.* The descriptor writes a `floatinlet_new` inlet `c:float` (the
selector is the class's own `float` slot, so no forwarding inlet: `peakamp~`'s `ft1` is a method), and `pd_ext_q` lowers a float
into it as one `QStmt::ExtCall` whose `method` is `EXT_INLET_METHOD + k` (`1 << 30`, between the method indices and
`EXT_CLOCK_METHOD`), one float argument and no arms; the generated call is the `pdlang_ext_call_f` of every method (the IR did
not change), and the shim's `pdlang_ext_call` sends a method from that range to the inlet as a `float` message
(`inlet_recv`, which stores it in the slot of `floatinlet_new`). `docs/STATE-ABI.md` names the method index as part of the ABI.
Any other message into such an inlet lowers to no statement, so it is dropped silently where Pd posts: a host receiver may
send any message, so it cannot be refused (the drop is a unit test, `ext_q_tests.rs`, because the post would enter a probe's
trace). A float into the right inlet needs no `[t f]` in front; a list of two or more floats into a MAIN inlet of a class with
more than one inlet stays refused by name (`PD_EXT_MSG_REFUSAL`: Pd's `obj_list` would write the second float into the next
inlet), so a host float into a main inlet still goes through `[t f]`. A message into an inlet of the class that is neither the
main one, a forwarding one nor a `floatinlet_new` one is refused as before (`PD_EXT_INLET_REFUSAL`; no lowered class has one
now). A feedback path from an outlet to the same instance stays refused (`PD_EXT_REENTER_REFUSAL`), a write included: Pd would
just write the slot, but the call would run inside the instance's own callback. hvcc mode is untouched: the classes are still
unknown there. The default-selector irdiff against the base (2235 rows, 8981 comparisons) shows 0 differing rows in hvcc mode and,
in libpd and pdlang mode, 64 (256 comparisons), exactly the `p266` rows, each of which the base refuses (`tag=own`, rc 15 vs 0
for the render kinds, 1 vs 0 for the driver and ARM ones); no row of the earlier sets moved. (2) *The
classes.* `poltocar` and `cartopol` have `bang` and `float` methods and no creation argument; each call sends out of outlet 1
(`amp * sinf(phase)`, `atan2f(imag, real)`) and then out of outlet 0 (`amp * cosf(phase)`, `hypotf(real, imag)`), so the
traces read `o1` before `o0`. `split` has a `float` method only (a bang is dropped; Pd posts `no method for 'bang'`), two creation
floats (min and max, swapped when the first is larger) and two `floatinlet_new` inlets that write min and max without sorting
them again (a minimum above the maximum sends everything out of outlet 1): a float inside `[min, max]` goes out of outlet 0 and
any other out of outlet 1, both as `(int)f`, which is undefined for a NaN or a float beyond +-2^31 (the rows stay within
+-1e9). The library builds all 45 for native, wasm32 and thumbv7em. Evidence: `externals-pd` rows `p266*` (64: 14 `poltocar`, 14
`cartopol`, 16 `split`, 10 `rdiv`, 10 `rminus`; 439 rows in all) vs libpd running the real C, every row audible and inf dB in both
modes with a line-exact trace: the right inlet written with a float, a `float x` message and a `list x` (rows 05 and 06 of
`rdiv` / `rminus`, row 14 of `poltocar` / `cartopol`) and then fed with a float or a bang, a bang first, two writes before a
float, `split`'s arguments (none, one, two, swapped) with its bounds written, a minimum above the maximum, a float on, below and
above each bound, negative, fractional and large (+-1e9) floats, a `[metro]` counter, a host float straight from `[r]` into a
right inlet and through `[t f]` into the main inlet, a `[pd sub]` with an inlet for each inlet, a class feeding another and two
boxes of one class. The sinf / cosf / atan2f / hypotf rows are inf: the libpd side and the pdlang side build these sources with the
same flags (`EXT_LINKED_FLAGS`, IEEE `-O2`) and the same libm. `cyclone-ext` signal row `p262_zzz_control_classes` holds the seventeen control
classes, inf in both modes.

**DE14 (DEL8b, M10): `maximum` and `minimum`, and the length of a call.** The two cyclone control classes that take a `list`
lower in libpd and pdlang mode (`PD_LOWERED_CONTROL_EXTERNALS` holds nineteen, 47 C externals in all with the 28 units); hvcc mode
keeps refusing every external. (1) *The length of a call.* `pdlang_ext_call_f` copied the message into a `t_atom a[64]` and
silently cut `argc` to 64, so a list of 65 or more floats into a class with a `list` method would have run its first 64 and
differed from libpd with no refusal. Its buffer now holds 256 floats, cyclone's own bound on a list (`PDCYMAXN`, `maximum.c`
and `minimum.c`): `ext_q.rs` refuses at build time a message that would call a method with more floats
(`EXT_CALL_MAX_FLOATS`, `PD_EXT_LIST_REFUSAL`, naming the class and 256), and the shim returns 0 and runs nothing for an `argc`
past `PDLANG_EXT_CALL_MAX` instead of cutting it, which only a hand-written host reaches. The two constants are the same number
and each comment says so (a unit test reads the C one). The buffer stays on the stack, so a call made inside an outlet hook
reads its own frame (the buffer is 4 KB of `t_atom` on a 64-bit host and 2 KB on wasm32 and Cortex-M, on the call's stack). The bound is on the floats of the call, not of
the message: a list of 300 into a class that takes only a float method is a call of one float. No other bound sits between the
patch file and the call: a message box of 256 floats parses, lowers to a call with 256 arguments (the generated stack array holds
them) and runs, and a box of 257 is refused with the text above, in both pd modes (`ext_q_tests.rs`, `driver/tests.rs`, and
the `p267` rows for 64, 65, 128 and 256). A list of more than 256 atoms does nothing in Pd (`maximum_list`, `PDCYMAXN`), which
is why refusing one is the honest answer: running nothing would be right for these two classes and wrong for another class with
a `list` method. The outlet hook's `float f[64]` (`pdshim.c` `emit`) is a separate bound: an outlet message of more than 64
atoms reaches the arm with `argc` 64, which matches no arm; no lowered class sends more than one float per outlet call. (2) *The
classes.* Each call sends the index out of outlet 1 and then the value out of outlet 0, so the traces read `o1` before `o0`; a
float is compared with the test value (the right inlet, a `floatinlet_new` one, so a write: DE13), a bang repeats the last pair
and a `list` sends the largest (smallest) float of up to 256 and its index and makes the second largest (smallest) the test value;
an empty list is a bang and a list with no float does nothing, which the queue cannot send (a symbol into either class is
refused by name as before). A float into the main inlet runs the `float` method, never the `list` one, as in Pd, and a list
of floats into the main inlet needs no `[t f]`: the class has a `list` method, which `resolve_ext_msg` takes before its
"more than one inlet" refusal. A NaN or an infinity enters no row; control `[max]` and `[min]` of a NaN differs from Pd and
is a separate finding. (3) *Evidence.* `externals-pd` rows `p267a*` (`maximum`) and `p267b*` (`minimum`), 19 each, 477 rows in
all, vs libpd running the real C: creation argument none, positive and negative, float streams above, on and below the test
value, a bang before, in and after a stream, lists of 2, 3 and 8 floats and of one and none with a tie, floats after a list, the
right inlet written with a float, `float x` and `list x`, lists of 64, 65, 128 and 256 floats with the extreme at the first, a middle
and the last index, two boxes with different arguments, a host float through `[t f]` and straight from `[r]` into the main inlet
and into the right inlet, a `[pd sub]`, a `[metro]` counter and one class feeding the other. Every row is audible, inf dB and
line-exact in both pd modes. `cyclone-ext` signal row `p262_zzz_control_classes` holds the nineteen control classes; the library builds all 47
for native, wasm32 and thumbv7em. `linedrive`, whose outlet sends a list, is DE15.

**DE15 (DEL8b, M10): `linedrive`, and an outlet that sends a list.** The cyclone control class `linedrive` lowers in libpd and
pdlang mode (`PD_LOWERED_CONTROL_EXTERNALS` holds twenty, 48 C externals in all with the 28 units); hvcc mode keeps refusing every
external. Its one outlet sends a LIST of two floats, `[value delay]` (`outlet_list(.., 0, 2, x_outvec)`, `linedrive.c`), the first
class whose outlet is not `c:float`. (1) *The descriptor says how long the list is.* An outlet token is `c:<type>`, the type
symbol the constructor gave `outlet_new`; for a `list` outlet the generator writes the length after it, `c:list2`
(`ext_descgen.py` `list_outlets`). It measures that length as the atom count of every message the class sent out of the outlet
while `measure_sends` probed it (the host driver's `emit` line carries the atoms), and refuses the class, naming the outlet, when
the count is not one constant of 1 to 64: the shim's outlet hook buffer (`float f[64]`,
`pdshim.c` `emit`) clips a longer message, so a longer one could not be lowered whole. The descriptor reader (`ext.rs`) holds the
same bounds (`LIST_OUTLET_MAX`) and refuses an outlet token `c:list`, `c:list0`, `c:list65` or `c:list02` by name, so a hand-written
or regenerated descriptor cannot reach the queue with a length the arm cannot carry (`Let::list_len` reads it). `sends` is
unchanged: it counts messages, one per call for `linedrive`. (2) *The arm.* `ext_arms` allocates N consecutive locals for a
`c:list<N>` outlet (one for `c:float`), builds the arm with `nfloats: N` and emits the downstream message
`[F(L(param)), .., F(L(param + N - 1))]`; the generated hook and the reference machine already ran an arm when the outlet and the
`argc` equal `nfloats` and bound each float, so no code below `ext_arms` changed. `PD_EXT_OUTLET_REFUSAL` stays for a connected
outlet that is neither `c:float` nor a sized list, with its text. The simpler design the task left open (the type token carrying
the length) is the one taken: no field was added to `Let`, and the length is read where the arm is built. (3) *What stays
refused.* A list of two or more floats into the main inlet: `linedrive` has no `list` method and two inlets, so Pd's `obj_list`
would write the rest into the right inlet, which is not lowered (`PD_EXT_MSG_REFUSAL`, a unit test); a list of one float is a
float call; a bang has no method (Pd posts `linedrive: no method for 'bang'`, pdlang drops it and posts nothing), so no row sends one.
The right inlet is a `floatinlet_new` one (DE13): a float, `float x` or `list x` writes the delay, nothing is sent. (4) *The
message kind.* The shim hook passes the atoms of a message, not whether it was `outlet_float` or `outlet_list`, so a list of one
float and a float look alike downstream. Pd treats them alike (`pd_defaultlist`), and `linedrive` always sends two atoms, so no
row reaches the difference. (5) *Evidence.* `externals-pd` rows `p268a*`, 24, 501 rows in all, vs libpd running the real C, every
row audible, inf dB and line-exact in both pd modes: creation none, `10 20` (exponential), `10 20 1` (linear), `10 20 1.5 5`,
a negative maximum input, a negative maximum output, a maximum input of 0, curves below and next to 1, floats above, at and below
the maximum input and at minus it, fractions, 1e-20 on either side of 0 (the epsilon branch), large and negative floats (an
exponential output of -0 prints `-0` in both), the right inlet written before the floats (a float, `float x`, `list x`) with the
delay in the output, a list of one float, two boxes, a host float into the main inlet (through `[t f]`) and into the right inlet,
a `[pd sub]`, a `[metro]` counter, and the list into `[print]`, `[unpack f f]`, `[pack f f]`, `[+ 1]`, `[route 5]`, `[line]`
and `[t f f]`, and one `linedrive` feeding another through `[unpack f f]`. Every sink held; `[list length]` is out (`@hv __list`
is not lowered). `cyclone-ext` signal row `p262_zzz_control_classes` holds the twenty control classes; the library builds all 48 for native,
wasm32 and thumbv7em. `libpd.a` lacks the class, so the oracle driver and the pdlang side both build `linedrive.c` with
`EXT_LINKED_FLAGS` (IEEE `-O2`, `plibpd.py`) and the same libm: its `exp` and `log` (the file defines `expf` and `logf` as the double
functions) give the same bits and the rows are inf.

**DE16 (DEL8b, M10): `svf~`, `scale~` and `trapezoid~`, and the first class with four signal outlets.** The three cyclone audio
classes lower in libpd and pdlang mode as signal units through the shim (`PD_LOWERED_EXTERNALS` holds thirty-one, 51 C externals in
all with the twenty control classes); hvcc mode keeps refusing every external with the text it printed before. No lowering code
changed: a class is lowered by being in `PD_LOWERED_EXTERNALS` with its descriptor embedded (`ext.rs` `DESCRIPTORS`), and the
unit builder reads its lets and its `inlet_scalars` from the descriptor. `svf~` has three signal inlets and four signal outlets
(low-pass, high-pass, band-pass, notch), the widest unit so far (`zerox~` and `cross~` have two): the shim's outlet table holds 64,
so 16 `svf~` boxes fill it and the 17th is refused with the count (a unit test in `ext_q_tests.rs`). `scale~` has six signal
inlets and one outlet, `trapezoid~` three and one. (1) *The main inlet.* `trapezoid~` calls `CLASS_MAINSIGNALIN` (`trapezoid.c`
line 174), so a float into its main inlet is the input's constant signal, as in pdlang. `svf~` and `scale~` declare the main
signal inlet with `class_addmethod(c, nullfn, gensym("signal"), 0)` and do not: Pd drops a float there with a post, pdlang takes
it as a constant signal, the known deviation `float-main-inlet` (`DESIGN-compat.md`), which this change only adds the two classes
to; no row sends a float into the main inlet of either. (2) *What stays refused.* Each class has methods beside `dsp` (`svf~`:
`clear hz Hz linear radians`; `scale~`: `classic`; `trapezoid~`: `lo hi`), and a message into a lowered unit that is not a float
is refused naming the class (`methods of C externals are not lowered yet`). So is a symbol creation argument, because
`inlet_scalars` reads the arguments by position: `svf~ 100 0.5 lowpass`, `scale~ 0 127 0 1 foo` and `trapezoid~ 0.2 0.8 @lo 0.1`
print `` `<class>` (object 1): the symbol argument `<symbol>` is not lowered for a C external yet `` in both pd modes (so does
`scale~ 0 1 0 1 2 @classic 1`, which is why the `exp` / `log` branch of `scale.c`, reached only with `classic` set, has no row).
(3) *Scalars.* `inlet_scalars` are `svf~` `1=arg0:0 2=arg1:0.00999999978`, `scale~` `1=arg0:0 2=arg1:127 3=arg2:0 4=arg3:1 5=arg4:1`,
`trapezoid~` `1=arg0:0.100000001 2=arg1:0.899999976`; an inlet nothing reaches reads its scalar through a constant `sig~`, and a
float message into it starts the message-driven `sig~` at it. `svf~` reads the first sample of its frequency and Q inlets once per
block, so a signal there steps per block, as in Pd. (4) *Libm.* `svf~` calls `sinf` and `scale~` the double `pow`; both sides build
the C with the same flags and libm, and every row is inf. (5) *Evidence.* `externals-pd` rows `p269*`, 55 in all (20 `svf~`, 17
`scale~`, 18 `trapezoid~`, the last count holding the row of the three in series), 556 rows in all, vs libpd running the real C,
every row audible, inf dB and line-exact in both pd modes: creation arguments alone, none, a signal over the arguments, a float
from a message box and from a host message into the non-main inlets, `noise~` / `osc~` / `phasor~` sources, a source that stops,
each outlet of `svf~` alone and all four together, a Q of 0.05, 0.8 and 0.95, a frequency of 0, a negative one and one past the
Nyquist frequency (the class clamps them), `scale~` with exponent 1, 2, 3, 0.5, 1.5, 0 and a negative one, an input range
reversed, an input past both ends of its range, both signs, the input and output ranges swept by signals, `trapezoid~` with
fractions equal, `0 1`, `1 0`, reversed, past the unit interval and the defaults, after `lrshift~ 5`, in series, and inside a
`[pd sub]`. `cyclone-ext` signal rows `p270_*`, 27, 146 in all, inf in both modes; the `_zz` probe `p262_zz_all29_classes` holds all 31 units
and `choice`: 32 instances, 32 classes, 38 inlets and 37 outlets, within the shim's tables. The library builds all 51 classes for
native, wasm32 and thumbv7em (`externals/build.sh`, 52 objects with the shim).

**DE17 (DEL8b, M10): `change~`, `overdrive~`, `mstosamps~` and `sampstoms~`, the audio classes whose main inlet has a float
method, lowered for their signal path only.** The four lower in libpd and pdlang mode as signal units
(`PD_LOWERED_EXTERNALS` holds thirty-five, 55 C externals in all with the twenty control classes); hvcc mode keeps refusing
every external with the text it printed before. They are the lowered classes whose descriptor `methods` line holds `float`
(`change.c` `change_float` sets the value the next sample is compared with, `overdrive.c` `overdrive_float` sets the drive and
rewrites the second inlet's scalar, `mstosamps.c` / `sampstoms.c` send the converted float out of a control outlet), and the
unit builder's reading of a float into an inlet as that inlet's constant signal is wrong for all four: `change~` and
`overdrive~` register the main signal inlet with `class_addmethod(c, nullfn, gensym("signal"), 0)` beside the float method, and
the converters use `CLASS_MAINSIGNALIN`, so in Pd a float there is a call, not a signal. (1) *What is refused.* `ext_unit_inlets`
(`lower/unit/ext.rs`) refuses any edge into inlet 0 of such a class that is not a signal (a message box, a number box, a
`[r x]`, a `[t b]`, a `[loadbang]`) in both pd modes, with ``control: message edge from `<src>` (node N) into `<class>` (node M)
inlet 0: the main inlet of `<class>` has a float method, which a message would call, and the float method of a C external is
not lowered yet (only its signal path is)``; it finds the classes by the `float` in the descriptor's `methods`, not by a list
(a unit test pins that the four are the only ones). Calling the float method at run time is a later step; every other message
(`clear`, a list, a symbol) stays a method call and is refused as for any unit. A float into `overdrive~`'s second inlet is not
the method: it is that signal inlet's constant, as for every lowered class, and its drive (`inlet_scalars 1=arg0:0`) is the
constructor's float. (2) *The converters' control outlet.* `mstosamps~` and `sampstoms~` have the outlets `s c:float`;
`unit_class` counts the signal outlet only, so each is a one-in one-out unit, and the control outlet fires only from the float
method. An edge out of a control outlet of a unit class (not `avg~` or `peakamp~`, whose control outlet the run-time queue
drives) is refused naming the class (``control: edge from outlet 1 of `mstosamps~` (node N) to node M: that outlet only sends
from the float method of `mstosamps~`, and the float method of a C external is not lowered yet``); without the refusal the build
accepted the edge silently (`dev queue-diag`: `queue: OK`, rc 0). The test `every_lowered_external_has_an_embedded_descriptor_of_signal_lets_but_a_mixed_ones_outlet`
names the two converters and asserts their outlets are exactly `s c:float`; it is not weakened for any other class. (3) *Libm.*
`overdrive~` calls `powf`; both sides build the C with the same flags and libm and every row is inf. (4) *Evidence.*
`externals-pd` rows `p271*`, 37 in all, 593 rows in all, vs libpd running the real C, every row audible, inf dB and line-exact in
both pd modes with nothing posted by Pd: `change~` on a rising, falling, wrapping, noise and constant source; `overdrive~` with a
drive of 0, 0.5, 3, -1 and 1.5, an input in range and past +-1, the drive as a signal, as a `[loadbang]` float and as a host
message mid-run; the converters on `osc~`, `noise~` and `phasor~` with a `*~` bringing the 48-fold output into range; each class
after `lrshift~ 5`, behind a source that stops and inside a `[pd sub]`; a host message setting the source's frequency
(`change~`); four chains of two or three boxes. `cyclone-ext` signal rows `p272_*`, 19, 165 in all, inf in both modes. Thirty-five unit classes and
`choice` do not fit one patch's 32 classes, so the four are held by a second `_zz` probe, `p272_zz_four_float_method_classes`,
beside `p262_zz_all29_classes`. The library builds all 55 classes for native, wasm32 and thumbv7em (`externals/build.sh`, 56
objects with the shim).

**DE18b (DEL8b, M10): `scale`, the control class of a list method that sends as many atoms as it got.** The cyclone control
class `scale` (`control/scale.c`, not the audio `scale~`) lowers in libpd and pdlang mode for the path a float or a bang takes
(`PD_LOWERED_CONTROL_EXTERNALS` holds twenty-one, 56 C externals in all with the thirty-five units); hvcc mode keeps refusing every
external with the text it printed before. It has a `bang`, a `list` and a `classic` method and five `floatinlet_new` inlets (the
minimum and maximum input, the minimum and maximum output and the exponent, set by up to five creation floats: `A_GIMME`). A float
into the main inlet reaches `scale_list` as a list of one (`pd_defaultfloat`, no float method); the result goes out of the one
untyped outlet by `outlet_list`, except that a bang before any message sends one float by `outlet_float`, and a bang after a
message scales the last list again. (1) *The outlet.* The outlet is `outlet_new(.., 0)`, which the generator writes `c:anything`; the
queue lowers `c:float` and `c:list<N>`, so the descriptor carries `c:list1` (`list_length` in `ext.rs` takes 1 to 64 now: a list of
one atom is what `pd_defaultlist` gives a float method as a float, and a `[print]` shows a list of one as a float (`out: 11.25`, with no `list`), which
the p273 rows hold). The generator (`ext_descgen.py` `list_outlets`) writes it for an untyped outlet that sent one atom for every
call whose message carried at most one atom, on an instance that had had no longer message (`measure_sends` `one_atom`: a bang or
an empty list after a list of nine sends nine). The arm is the `c:list<N>` one with N = 1 (one local), so `queue_gen/ext.rs` did not
change; the one-atom `outlet_list` and `outlet_float` are one message to the shim's hook, as `pd_defaultlist` treats them. (2) *What is
refused.* `scale` sends as many atoms as the list it got, which `c:list1` does not state, so a class with a `list` method and a
`c:list1` outlet (`ExtClass::sends_the_list_it_got`) is called with no list of two or more floats: a message box `1 2`, `list 1 2`
or an edge from a `[pack f f]` is refused at build time naming the class (`PD_EXT_LONG_LIST_REFUSAL`). The `classic` message, which
switches `check()` to the exponential formula, is refused too (`UNLOWERED_METHODS`, `PD_EXT_METHOD_REFUSAL`), and a symbol or any
other message that is not a float by the existing `PD_EXT_MSG_REFUSAL`; `@classic` is a symbol creation argument, refused as for every
C external (`PD_EXT_ARGS_REFUSAL`). Each has a unit test in `ext_q_tests.rs`. (3) *The heap.* The `list` method resizes its two one-atom
buffers (`t_resizebytes`) on every message, and the shim's `resizebytes` to a block of the same size allocates the new block before
it frees the old one: a heap of the constructor's 32 bytes (two `t_atom`) drops the first message (`heap full (16 bytes requested),
message dropped`), 48 runs a bang, floats and lists of one with no failed call. `heap_msg` is 16 (`ext_descgen.py` `MANIFEST`), so a
box has 48 bytes. (4) *Evidence.* `externals-pd` rows `p273a*`, 32, 625 in all, vs libpd running the real C, every row audible, inf dB
and line-exact in both pd modes: no creation argument, `0 10 0 100`, exponents 2, 0.5, 0, a negative creation exponent and one
written at run time (1 is the linear branch), 1.0000001 and 2.5, reversed output and input ranges, the input at, beside and past the
minimum input, `5 5 0 1` with exponent 1 and 2 (NaN at 5, infinities beside it, which the trace prints alike), a bang before any
input (a float) and after one (a list), `list x`, `float x` and an empty list, the five inlets written before floats and a bang, two
boxes, a host float into the main inlet and into the maximum output, a `[pd sub]`, a `[metro]` counter, the list of one into
`[unpack f]`, `[pack f f]`, `[+ 1]`, `[route 5]`, `[line]` and `[t f f]`, and one `scale` feeding another. `cyclone-ext` signal row
`p262_zzz_control_classes` holds the twenty-one control classes; the library builds all 56 for native, wasm32 and thumbv7em
(`externals/build.sh`, 57 objects with the shim; `scale_setup` and the audio class's `scale_tilde_setup` are the only global symbols
of the two files). `libpd.a` lacks the class, so the oracle driver and the pdlang side both build `scale.c` with `EXT_LINKED_FLAGS`
(IEEE `-O2`) and the same libm: its double `pow`, `exp` and `log` give the same bits and the rows are inf.

*Built (DE18a, DEL8b, G6).* A box spelled `cyclone/<class>`, where `<class>` is a lowered external (`is_lowered_external`:
`PD_LOWERED_EXTERNALS` or `PD_LOWERED_CONTROL_EXTERNALS`), is the class `<class>` in libpd and pdlang mode, as the real patch
sets spell their cyclone boxes (`cyclone/scale~`). The driver's unknown-class check admits the name and `else_knob_as_knob`
(`desugar.rs`, the first rewrite of `front_end_passes`) renames the box before every other rewrite, so the queue reports and the
graph walk see `<class>`; creation arguments and connections are unchanged and a box inside a `[pd sub]` or an abstraction body
is renamed too. hvcc mode renames nothing: `cyclone/<class>` stays an unknown class there, as does any `cyclone/<x>` whose `<x>`
is not lowered (`cyclone/zl`, `cyclone/flush`), and hvcc's own `libs/cyclone` names (`cyclone/sinx~`) are untouched. An
abstraction file `cyclone/<class>.pd` found on `-I` wins: the loader inlines it before the rename, so the box is the abstraction.

**Order and parallelism.** `BT3 -> DE3`; `DE1 || DE2 || BT3`; `DE1, DE2 -> DE3 -> DE4 -> DE5 -> DE6 -> DE7`; `DE8` after DE6;
`DE9 || DE6 || DE7`; DE10.. after DE5 and DE9. Pairs that must not share a cycle: DE3 and DE5 (both own `lower/build.rs`), DE4 and
DE5 (the baselines), any two owners of `docs/DESIGN-compat.md`, `lower.rs`, `control.rs`. **The first DEL8 build task, DE1, shares
no file with BT3 and may run beside it; nothing that edits `lower/unit.rs` (DE3) starts before BT3 lands.**

**DEL8a's acceptance:** the rows of the built-in classes vs libpd with the real external loaded (DE4 for the signal rows; DE5,
DE6, DE7 add their classes' rows), per row, in `libpd` and `pdlang` mode: the compliance suite's `tests/cases/externals.mk`,
every row exact (above the bar of >= 90 dB); an externals library's rows are `cyclone-ext`'s suite family, exact but where
its `deviations.tsv` says. DEL8a is
met when the five classes have their rows, DE8 has linked the device image and the operator has run it.

## 6. Escalations (for the Curator)

Written out in full in the spike's evidence (`escalations.md`); one line each here, none decided by this document:

- **E1 licence and dependency:** vendor the five DEL8a sources (Pd BSD, MSP's permission notice, cyclone BSD-3) and Pd's `m_pd.h`
  into the project tree with their notices; DEL8b adds the cyclone `shared/` and per-batch sources, or mounts a pinned cyclone
  checkout as a new CI input (`PDLANG_CYCLONE_SRC`, an image / `ci/container.sh` change).
- **E2 charter wording:** tick-start host messages apply to patches with a signal external; the charter says any external.
- **E3 scope line:** descriptors a Worker generates and the Curator commits are the whole entry path; a user-supplied external stays out.
- **E4 hardware / device:** the OWL proof of DEL8a needs the operator to run the image; the libm and soft-double link size on the pedal.
- **E5 library:** cyclone as DEL8b's library; ELSE needs a licence decision first.

## 7. Questions, unknowns and defects found (C6)

- **U1** The production shim's size (estimate 900-1200 lines) and the real cost of the `pd_typedmess` port.
- **U2** Whether the `ExtCall` arm survives every analysis that reads pass 0 of `bq_passes` (1.2): first test of DE5.
- **U3** The `-ffast-math` margin against the image's own `libpd.a` build of `bob~` and `choice`: only the host-gcc `bob~` run is measured (inf).
- **U4** How `post` / `pd_error` text reaches the trace in pdlang (the print hook's label and atom form): the leg compares console posts by value, so DE5 may choose the form; line-exact is open.
- **U5** Whether any external reads the `CLASS_MAINSIGNALIN` field in `perform` (2.4).
- **U6** OWL: the block size a pdlang patch is called with, the device time of any external, the flash cost of newlib's libm and soft-double (the unit design's U2, still open).
- **U7** The 7 unmapped cyclone names, and the admitted classes the generator may still fail to describe (a variadic with no fitting size rule, a perform-time allocation): DE9 reports the final admitted number.
- **U8** `sigmund~`-class heap rules (arguments a 4096-point window): the first variadic-size class, not in DEL8a.
- **U9** `proxy inlets` (11 classes) need `inlet_new` to a second object and message forwarding; designed no further, refused in v1.
- **U10** Pd's order between `loadbang` and an object's `dsp` method when a patch opens with DSP already on (2.4): measured in DE3's first probe.
- **U11** Whether `pdlang_ext_*` calls from a unit body need the object's `--symbol-prefix`; the callback table makes the shim -> pdlang direction prefix-free, the pdlang -> shim names are prefixed by DE1's build script.
- **D1 (defect in the inventory)** `libinv` counts `lrshift~`, `bob~`, `choice`, `loop~`, `sigmund~`, `bonk~`, `fiddle~`, `pique` as vanilla (`vanilla-0.56-5.tsv:251-260` "refused: unsupported object class"), though they are externals shipped in `extra/`: DEL8a's three Pd-extra classes are therefore already "known" and refused today by name, not unknown.