# `clone` in the pd modes

Built: CL0, CL1, CL2, CL3b and CL4 (section 4). In `libpd` and `pdlang` mode the loader expands a `clone` of an abstraction
with control and signal ports (`crates/pdlang-front/src/pdtree/clone.rs`, the `clone` branch of `Expander::expand` in
`crates/pdlang-front/src/pdtree.rs`); its rows are the `p369`, `p374`, `p376` and `p378` families (`tests/cases/clone.mk`,
`tests/patches/clone/`), and the `pvan_clone*` rows of `tests/cases/vanilla.mk` compile in both pd modes. hvcc mode
keeps its refusal (hvcc has no `clone`): the run-time control queue's text, "`clone` (object N): is not lowered by
the run-time control queue" (the row `p369a_n2-hvcc`). CL3's rows and measurements at scale are built (3.7, the `p379`
family), and so are a saved clone's `#A set` / `#A saved` records (CL3b, 3.8, the `p383` family); CL5 is not. The
sections below are the design as written before CL1; where a step built something else, the text says so (CL2: 3.6;
CL4: 3.4, 3.5; CL3b: 3.8).

The goal is vanilla Pd compliance (every patch vanilla Pd accepts, matching libpd) for the vanilla object `clone`
(`docs/VANILLA-SCOPE.md`). Every mode stays static (the module never allocates,
`docs/DESIGN-symbols.md` Q4): the instance count is fixed when the patch is loaded.

## 0. Basis

- Pd 0.56-5's `src/g_clone.c` at f009fd8d (810 lines; `sh tests/tools/pd_src.sh` prints the tree). Cited as `g_clone.c:N`.
- 18 probe rows `p278a`..`p278r`, not kept in the tree (each a `.spec`, the `.pd` that
  `python3 tests/tools/mkprobe.py` wrote from it, the abstraction beside it, `<row>.events.txt`; a `gen.sh` beside them
  regenerates all of them). Each ran in libpd (Pd 0.56.5) with
  `ci/container.sh run python3 tests/tools/plibpd.py --mode libpd --bin $SCRATCH_DIR/pdlang_cargo_target/debug/pdlang
  --rows <rows file> --work $SCRATCH_DIR/work`; every row with a `clone` box has the verdict `refused` on the pdlang
  side (`clone` is not lowered), the Pd side rendered, and `work/libpd/<row>/pd.trace.txt` (the print and `error:`
  lines) and `pd.f32` (the audio) are what the tables below quote. A line `@T text` is the host time in ms (one
  512-frame block is 10.667 ms; `go1` fires in block 0, `go2` in block 1, ...); `error:` lines are Pd's console posts,
  which enter the trace. The probes are not in `ci/run.sh`.
- The usage of `clone` in the libraries. The census of the libraries holds only which abstractions use `clone` and what
  else each one needs (18 ELSE abstractions, 18 boxes: the `clone` row of `used-objects.tsv`); it holds no box text.
  The ELSE sources are not in the container's mounts, but a checkout of ELSE at the census's commit (ea4610c) on the
  host was readable outside the container, so the table in 1.2 comes from a read-only parse of those `.pd` files (a
  script that lists each `clone` box, the boxes wired to its inlets and the boxes it feeds; not kept in the tree).
  What neither the census nor the files show (the contents of sub-patches that feed a clone) is marked unknown.

## 1. (a) What vanilla `clone` does, measured

### 1.1 The object

Creation, `g_clone.c:609-716` (`clone_new`): `clone [-s <start>] [-x] [-d|-di|-do] <abstraction> <n> [args...]` or the
count before the name, `clone ... <n> <abstraction> [args...]` (`:649-656`; p278h row C). Anything else posts
`usage: clone [flags] <name> <number> [arguments]` (`:715`; not probed). The inner abstraction is made once to read its
inlet / outlet counts and kinds (`:662-701`), then `n` copies exist (`clone_setn`, `:369`).

The clone box has the abstraction's inlets and outlets, signal or control as the abstraction's own are (`:666-701`);
an abstraction with no inlet gets one fake control inlet (`:683`, not probed). The inlets and outlets are made at
`:666-701`.

| What | Pd | Evidence |
|---|---|---|
| `$1` of instance `i` | `start + i` (`-s`, default 0); `$2..` are the creation arguments after the count | p278a, p278h, `g_clone.c:661`, `:386` |
| `-x` | no instance number: `$1` is the first creation argument | p278h row B: `ARGS: 7 8 0` for both instances |
| Instance number | a `-s` start shifts it: `clone -s 5 p278_a 2` prints `ARGS: 5 0 0` and `ARGS: 6 0 0` | p278h row D |
| `$0` | distinct per instance, allocated after the parent's | p278i: `D0: 1004 0`, `D0: 1005 1`, `D0: 1006 2`, parent `MAIN0: 1003` |
| Loadbang | every instance's loadbang runs once, instance 0 first, before the parent's own loadbangs (also those of boxes before the clone); an ordinary abstraction does the same | p278f `LB: 0 / LB: 1 / LB: 2 / MAIN1: 1 / MAIN2: 2`; p278o `LB: 7 / MAIN1: 1 / MAIN2: 2` |

### 1.2 How the 18 ELSE abstractions use it

Source: ELSE at ea4610c, parsed as 0 says. The box text is in the second
column. "Messages" are the message boxes of the file that start with a `clone` method (`all`, `resize`, `set`, `vis`);
what the sub-patches (`pd route`, `pd init`, ...) send into the clone is not listed there: unknown. "Instance ports"
counts the inlets and outlets of the clone box that have a connection in the file (an unconnected port is not
counted).

| Abstraction | `clone` box | Messages found in the file | Instance ports |
|---|---|---|---|
| bpbank~ | `-x -do else/bpclone 1` | `all ramp $1`, `resize $1` | 1 signal in, 1 out (summed after) |
| float2imp~ | `-do else/float2imp.unit 1` | `all bang`, `resize $1` | `outlet~` |
| superosc~ | `-d else/superosc.unit 1` | `resize $1`, 4x `set $1` (target unknown) | 5 inlets (3 `inlet~`), 2 outlets |
| resonbank~ | `-x -do else/resonbank.unit 1` | `all ramp $1`, `resize $1` | 3 inlets, 1 outlet |
| resonbank2~ | `-x -do else/resonbank2.unit 1` | `all ramp $1`, `resize $1` | 3 inlets, 2 outlets |
| float2sig~, f2s~ | `-do -x 1 else/float2sig.unit` | `all $1`, `resize $1` | 3 inlets, 1 outlet |
| synth~ | `-do synth.voice.template 1` | `resize $1`, `vis 0 1` | 1 inlet, `outlet~` |
| gaterelease~, gatemin~, gatehold~ | `-x -d else/gate<..>.unit 1` | `all $1`, `resize $1` (fed by `nchs~`: the input's channel count) | 2 inlets, `outlet~` |
| oscbank~ | `-x -do else/oscbank.unit 1` | `all ramp $1`, `resize $1` | 1 inlet, 1 outlet |
| vocoder~ | `else/vocoder.band_clone 1` | `all q $1`, `resize $1` (through `s $0-clone` / `r $0-clone`) | 3 inlets, 1 outlet |
| presets | `else/presets.send.clone 16` | `all exp/i-mode/interp/morph-time ...`, `resize $1`, 2x `set $1` | 1 inlet |
| freeze~ | `50 else/freeze.osc.clone~` | none | 1 inlet, `outlet~` |
| grain.sampler~, grain.synth~ | `else/grain.<..>.grain 256 $0` | `all set $1`, `all sync 1`, `all <param> ...` (through `else/insert all`); grain.synth~ also `<n> bang` from an `else/loop 16` (the other two: not read) | 2 `outlet~` |
| grain.live~ | `else/grain.live.grain 256 $0-buf $0` | the same | 2 `outlet~`, 2 inlets |

(`pluck.m~` and `plaits.m~` of ELSE's `Merda` folder also use `-d ... 1`; they are not among the census's 18.)

What the table gives:

- 12 of 18 use `-d` or `-do` (the multichannel flags: `-d` is `-di` and `-do` together, `g_clone.c:641-647`); none uses `-di`
  alone, and `-s` is used by none.
- 14 of 18 create `1` copy and send `resize $1` at run time (from `args`, `nchs~` or a user message): a count that is
  not known at compile time. The 4 that have no `resize` message are freeze~ (50), grain.sampler~, grain.synth~
  and grain.live~ (256 each). presets (16) has a `resize` message too.
- The messages are `all ...`, `resize`, `vis`; grain.synth~ also routes by instance number (`<n> bang`). `next` and `this` appear nowhere in these files (the sub-patches are
  unread: unknown); `set` boxes exist but their target is not shown.
- Even where `clone` is the only vanilla blocker, ELSE's own objects remain (the census, `abstractions.tsv`: freeze~ needs
  `sigmund~` and `v` too; the grain abstractions need `args`, `dollsym`, `insert`, `lb`, `loop`, `message`; vocoder~ needs
  `noisegate~`, `norm~`, `order` ...). ELSE's compiled classes are not lowered at all today (`INVENTORY.md` of the
  census: "none lowered except `tanh~`"), so `clone` alone unblocks none of the 18 end to end: the value is vanilla
  compliance, the vanilla object, not ELSE.

### 1.3 Probe rows

Each row: what it asks, Pd's answer (trace lines), the `g_clone.c` line that decides it. `C:` lines are printed by the
instance `p278_c` (its message prefixed with its `$1`), `OUT:` lines by a `[print OUT]` on the clone's outlet.

| Row | Asks | Pd's answer | Decided by |
|---|---|---|---|
| p278a_n2 `clone p278_c 2`; go1 `0 5`, go2 `1 7 8` | `$1` per instance; a leading number as the route; what leaves the outlet | `@0.000 OUT: 0 0 5`, `C: 0 5`; `@10.667 OUT: 1 1 7 8`, `C: 1 7 8`. The number routes, is removed, and the outlet proxy puts it back in front | `:73-89`, `:167-179` |
| p278b_msgs `clone p278_c 3`; `3 1`, `-1 1`, `x 1`, `bang`, `2`, `1 symbol hi`, `1 foo 2` | out of range; a selector; a bang; a bare number; typed messages | `error: clone: instance number 3 out of range`; `... number -1 out of range`; `error: clone-inlet: no method for 'x'`; bang: `error: clone: no instance number in message`; `2`: `OUT: 2 2`, `C: 2` (an empty list reaches instance 2); `1 symbol hi`: `OUT: 1 1 hi`; `1 foo 2`: `OUT: 1 1 foo 2` | `:73-89` (`:78-79` no number, `:80-83` range, `:84-85` a symbol after the number is the selector), the `clone-inlet` class has `list` but no `anything` method (`:765-781`) |
| p278c_start1 `clone -s 1 p278_c 2`; `1 5`, `2 6`, `0 4`, `3 4` | `-s` | `OUT: 1 1 5`, `OUT: 2 2 6`; `error: clone: instance number 0 out of range`, `... 3 ...` (the message prints `n + start`) | `:80-83`, `:633-637` |
| p278d_all `clone p278_c 3`; `all 4`, `all 1 2`, `all symbol hi`, `all`, `all 6` | broadcast | each instance 0, 1, 2 in this order, `OUT` then `C` for one instance before the next (depth first): `@0.000 OUT: 0 0 4`, `C: 0 4`, `OUT: 1 1 4`, ...; `all symbol hi` gives `hi`; plain `all` (no argument) prints nothing | `:122-129`, `:91-103` (`argc <= 0` returns) |
| p278e_nextthis `clone p278_c 3`; `next 1`, `next 2`, `this 3`, `set 5`, `this 5`, `next 7`, `fwd all 9`, `set 1` | the round-robin phase | the phase starts at n-1: `next 1` -> instance 0, `next 2` -> 1, `this 3` -> 1 (no move), `set 5` silent and the phase is 0 (`this 5` -> instance 0), `next 7` -> 1, `fwd all 9` -> all three, `set 1` silent | `:707`, `:91-120`, `:143-147` |
| p369u_phase `clone p369_c 3`, one message per host block (the suite row; CL2's measurement) | the phase in detail | `next 1` -> `OUT: 0 0 1`; `next 2` -> `1 1 2`; `this 3` -> `1 1 3`; `set 5` silent; `this 5` -> `0 0 5`; `next 7` -> `1 1 7`; `all 9` -> instances 0, 1, 2; `next 4` -> `2 2 4` (`all` keeps the phase); `set 1.7` silent; `this foo 2` -> `1 1 foo 2`; `set -0.5` silent (phase 0); a bare `next` prints nothing; `this 6` -> `1 1 6` (the bare `next` moved the phase); `next symbol hi` -> `2 2 hi`; `2 8` -> `2 2 8`; `this 10` -> `2 2 10` (a numbered message leaves the phase) | `:91-130` |
| p369v_start `clone -s 1 p369_c 2` | the phase vs `-s` | `next 1` -> `OUT: 1 1 1` (the phase 1 + 1 wraps to 0: instance 0, numbered 1); `next 2` -> `2 2 2`; `this 3` -> `2 2 3`; `set 1` silent; `this 5` -> `2 2 5` (`set` takes the index 0..n-1, not the number); `1 6` -> `1 1 6` | `:91-119` |
| p278f_loadbang | order of instance loadbangs vs the parent's | `LB: 0`, `LB: 1`, `LB: 2`, then `MAIN1: 1`, `MAIN2: 2`, all at `@0.000` | `:416-423`; the control p278o gives the same order for a plain abstraction |
| p278g_outorder `clone p278_o2 3`; `all 4`, `1 5` | order across outlets and instances | per instance: outlet 1 (the trigger's right side), then outlet 0, then the second receiver of outlet 0 (`OUT1`, `OUT0`, `OUTB`: connection order), instance 0 first; `1 5` only instance 1 | `:209-224` (each instance outlet is connected to one proxy of the same clone outlet) |
| p278h_args | creation arguments | A `clone p278_a 2 7 8`: `ARGS: 0 7 8`, `ARGS: 1 7 8`; B `-x ... 7 8`: `7 8 0` twice; C `clone 2 p278_a 7 8`: as A; D `-s 5 p278_a 2`: `5 0 0`, `6 0 0` | `:633-661` |
| p278i_dollar0 | `$0` | see 1.1: three different `$0`, all after the parent's | `canvas_new` per instance |
| p278j_sig2 `clone -s 1 p278_s 2`, `sig~ 1` -> `dac~` | signal in and out | both dac~ channels read 3.0 on every tick (1 x 1 + 1 x 2): each instance's `inlet~` gets the whole input and the outlets are added | `:558` (`tempio[i] = sp[i]`), `:595` (`dsp_add_plus`) |
| p278k_packout `-s 1 -do` | packed outputs | channel 0 is 1.0 (instance 1), channel 1 is 2.0 (instance 2): one 2-channel signal | `:511` (`signal_setmultiout` with `nchans * x_n`) |
| p278l_distin `-s 1 -d`, `snake~ in 2` of `sig~ 1` and `sig~ 10` | distributed inputs | channel 0 is 1.0 (1 x 1), channel 1 is 20.0 (10 x 2): instance j reads channel j mod nchans | `:481` (`offset = j % s_nchans`) |
| p278m_resize `clone p278_lb 2`; `resize 4`, `resize 0`, `resize 3`, `vis 0 1` | run-time count | `@0.000 LB: 0, LB: 1` then `LB: 2`, `LB: 3` (the new ones only); `@10.667 error: clone: can't resize to zero or negative number; setting to 1`; `@21.333 LB: 1`, `LB: 2` (the count was 1); `vis 0 1` prints nothing | `:151-165`, `:369-406` |
| p278n_inlets2 `clone p278_two 2` | the right inlet | `0 5` left: `L: 0 5`; `1 6` right: `R: 1 6`; `all 7` right: `R: 0 7`, `R: 1 7`; float `3` right: `error: clone: instance number 3 out of range` | `:73-89` (`i_n`) |
| p278o_plainlb | control of p278f | `LB: 7`, `MAIN1: 1`, `MAIN2: 2` | - |
| p278p_outproxy `clone p278_pass 2` | what the outlet emits | `1 foo 2` -> `OUT: 1 foo 2`; `1 symbol hi` -> `OUT: 1 hi`; `1 bang` -> `OUT: 1`; `1 float 5` -> `OUT: 1 5`; `1 list 3 4` -> `OUT: 1 3 4`; `1` -> `OUT: 1`. Always one list, the instance number first (the selector is kept only for a selector that is not list, float, symbol or bang) | `:167-179` |
| p278q_manual | the design's router written out | the lines of p278b (without its `error:` lines) and p278d's `all 4` are equal, line for line, to the clone's | 3.2 |
| p278r_frac `clone p278_c 3` | a fractional number | `1.7 5` -> instance 1, `-0.5 5` -> 0, `2.9 5` -> 2, `3.2 5` -> `error: clone: instance number 3 out of range`, `-1.5 5` -> `... number -1 out of range`: the number is cast to an int | `:80` |

### 1.4 From the source only (not probed)

`-d`, `-di`, `-do` (multichannel inputs and outputs: p278k and p278l measure them; `-di` alone is not probed);
`resize` also sends closebangs to the dropped instances (`:230`) and `canvas_loadbang` to the new ones (`:162-163`);
a count below 1 at creation is `clone: can't resize to zero or negative number; setting to 1` with one instance
(`:379`; p278m measures the message for a `resize`); `clone: can't clone '%s' because it's not an abstraction`
(`:197`); signal outputs of different channel counts (`:583-598`); the state save / restore of the editor
(`clone_save`, `clone_saved`, `clone_set`, `:320-365`: `#A set <i>` lines a saved patch may hold); `reload`.

## 2. (b) Scope of a first lowering

Static: the count `n` and the start are literals after the parent's `$` substitution (`Expander` already resolves them).

Taken (in steps, section 4):

| Form | Step |
|---|---|
| `clone [-s S] [-x] NAME N [args...]` and `clone [-s S] [-x] N NAME [args...]`, `N >= 1`, `S` an integer, creation arguments plain atoms | CL1 |
| a leading instance number (whole numbers; a message `<n> ...` goes to instance `n`) and `all ...` (every instance, in order) on every inlet | CL1 |
| the outlet proxy: every message an instance sends is a list led by the instance number | CL1 |
| `next`, `this`, `set` (the round-robin phase), when a message box wired to the clone sends one of them | CL2 (3.6) |
| `vis` (a no-op: libpd has no GUI, p278m prints nothing) | CL1 (dropped) |
| signal inlets and outlets of the abstraction (`inlet~` fans out to every instance, `outlet~` is their sum) | CL4 (3.5) |

Refused by name, with the reason:

| Form | Reason |
|---|---|
| `-d`, `-di`, `-do` | multichannel signals are out of the ABI (`docs/VANILLA-SCOPE.md` line 39: the ABI has fixed mono signal connections); 12 of the 18 ELSE users use them (1.2) |
| a message `resize ...` sent to the clone | a run-time count (the module never allocates); 14 of 18 ELSE users send one; refused where a message box wired to the clone starts with `resize` (a `resize` from another box cannot be seen and is dropped like any message the router rejects, with a `clone-run-time-source` warning: section 5) |
| a message `fwd ...` | re-dispatch of an arbitrary message through the proxy (`:143-147`); no recorded use |
| `N < 1`, `N` or `S` not a literal integer, a non-integer `-s` | Pd's behaviour for `N < 1` (one instance and an error) is not measured; a computed count is a run-time count |
| the abstraction is not found, or is a built-in class | Pd's text is `:191` / `:197` (an abstraction with no inlet is not refused: CL1 builds Pd's fake inlet of `:683`, one clone inlet wired to nothing, which drops every message as `clone_in_list` does when `x_nin` is 0; the row `p369t_fakein`) |
| a message `all bang ...`, or `all list` with nothing after, to a clone that may also be sent a bare `all` | the router's `[route bang]` on `all`'s path cannot tell them from a bare `all`, which Pd drops (`clone_in_this` returns for no atoms); refused where a message box wired to the clone holds one while a message box sends a bare `all` or another box is wired to the clone (3.2); lowered otherwise |
| a message `next bang ...` / `this bang ...`, or `next list` / `this list` with nothing after, to a clone that may also be sent a bare `next` / `this` | the phase's `[route bang]` cannot tell them from a bare `next` / `this`, for which Pd sends nothing; refused as `all bang` is, on the phase's path (3.6); lowered otherwise |
| a message `set <symbol>`, or a bare `set` | Pd posts "Bad arguments for message 'set' to object 'clone-inlet'" and keeps the phase, where CL2's `[t f]` would make `symbol x` a 0; refused where a message box wired to the clone holds one |
| the inner abstraction is recursive | the existing `abstraction-recursion` refusal of `Expander::expand` |

Warned, not refused: the methods refused above by the message box that holds them cannot be read in a message from
any other box wired to the clone (an `[r]`, a `[t a]`, an atom box, an abstraction's `[inlet]`), whose messages are
known only at run time. Such a clone builds the phase (3.6) and compiles with one `clone-run-time-source` warning
(docs/CLI.md "Warnings") at the clone box, naming the clone, each such box and what the expansion does with those
methods unlike Pd (section 5).

No-ops (accepted, nothing happens, as in libpd): `vis`, and the GUI-only `click` method of the clone box (never sent by a
patch).

Deviations accepted and documented in `docs/DESIGN-compat.md` by the step that builds them: Pd's console `error:` lines
for an out-of-range or missing instance number and a missing method are not reproduced (the message is dropped); a
fractional instance number is dropped where Pd casts it to an int (p278r).

## 3. (c) Lowering design

### 3.1 What exists

- `load_with` (`crates/pdlang-front/src/pdtree.rs:1050`) builds an `Expander` and calls `Expander::expand` (`:2070`)
  on the root file; the pd modes' entry is `load_patch_file_include` (`:983`; `builtin_first` is true for
  `libpd` / `pdlang`).
- `Expander::expand` walks the records of a file, resolves `$` in each object's class and arguments, takes
  `$0 = ++counter`, and for each `#X obj` whose class names an abstraction (`Expander::find`, `:2039`; a vanilla class
  is never one in a pd mode, `is_vanilla_class`, `crates/pdlang-front/src/vanilla_classes.rs:279`) calls
  `Expander::instance` (`:2372`).
- `Expander::instance` reads the abstraction file, takes the box's arguments from the atoms after the class
  (`r.atoms.skip(5)`, each a plain atom: `plain_value`), recurses with those arguments as `$1..`, and returns the
  records of the instance as a sub-canvas: `#N canvas` ... `#X restore x y pd`. The existing `pd` flattening
  (`legacy::flattened_with_arrays`, `:2565`, called by `load_with`) then makes the instance's `inlet` / `outlet`
  objects the sub-canvas's ports, ranked by x (`to_patch_ties`, Pd's tie rule `canvas_resortinlets`).
- `bad_connects` and `Expander::abs_ports` (`:1745`, `:2055`) count an abstraction's ports with `canvas_lets`
  (`:1722`) for the pd modes' "connection failed" warnings; `clone` is in `PORTS_UNMODELLED` (`:1516`), so a
  connection to or from a `clone` box is never checked.
- `clone` is in `VANILLA_PD_CLASSES` (`:1176`) and in `vanilla_classes.rs:55`, so it is a known class; its refusal is
  produced downstream (`B50_NOT_LOWERED`).
- `list prepend <n>` is lowered in the pd modes (CL0, `docs/DESIGN-control-runtime.md` section 85): the creation atoms are
  the stored list on the static schedule and on the run-time queue, a left-inlet message sends stored ++ message as libpd
  does (a list, a float, a bang, `symbol hi`, `foo 2`, `1 foo 2`, `foo`: line-exact, inf dB, p279a-d), and an unconnected
  right inlet keeps the creation atoms, which is all the router and the probe abstraction `p278_c` use. hvcc mode keeps
  its refusal ("`list prepend` with creation args after the sub-selector ..."), as do `list append <atoms>` and
  `list split <atoms>` in every mode. A right inlet set at run time is lowered when its message has the creation atoms'
  shape (queue cells, `docs/DESIGN-control-runtime.md` section 96) or is a constant a loadbang's message box sends in
  the init target; another shape is refused (`` `list prepend`: a run-time right inlet is not lowered by pdlang (...) ``). A host-fed `route all`,
  `t a a a` and `route 0 1 2` lower and run on the pdlang side: p279h is p278q's router with three `p278_c <n>` instances
  and matches libpd in both pd modes (3.2 item 3).

### 3.2 The expansion

One new branch in `Expander::expand`, for `class == "clone"` when `builtin_first`: parse the flags and the count as
`clone_new` does (`g_clone.c:630-662`), refuse what section 2 refuses, then replace the box with ONE sub-canvas whose
records the Expander writes itself, in the same place of the output text as `instance` writes an abstraction. The
parent's connections to and from the box keep their numbers because the sub-canvas is one box with the clone's ports.
The sub-canvas holds, in this order (the order is the object order that decides loadbang and DSP order, 3.4):

1. `inlet` objects, one per inlet of the inner abstraction, at increasing x (no ties: the pd-mode tie rule never fires).
2. For each instance `j = 0..n-1`: the instance, made by `Expander::instance`'s body with the `$1..` list
   `[start + j] ++ args` (or `args` alone with `-x`; `g_clone.c:661`, `:386`), each its own `$0` (`++counter`). The
   function splits: today's `instance` reads the file and the arguments from the box record; the part after "read the
   file, take the arguments" becomes a function that takes the file and the argument list.
3. For each inlet `k` a router, built of vanilla objects (`route`, `trigger`, `list prepend`; `docs/STATUS.md`: `route`
   full, `trigger` static; `list prepend <n>` lowers since CL0: 3.1):
   - `[route all]` takes `all ...` (its first outlet is the message without `all`, `x_connective.c` `route_anything`);
     that outlet feeds `[t a a ... a]` (n outlets, instance 0 on the RIGHTMOST outlet, so instance 0 gets it first: the
     trigger fires right to left), each outlet wired to inlet `k` of one instance (p278d: instance order 0,1,2).
   - the reject outlet of `[route all]` feeds `[route S S+1 ... S+n-1]` (`x_connective.c:557`: a list whose first atom is
     a float equal to one of the arguments goes to that outlet without that atom, as `outlet_anything` when the next
     atom is a symbol, as `outlet_list` otherwise, and as an empty list for a bare number: the same cases as
     `clone_in_list`, `g_clone.c:84-88`). Its outlet `j` is wired to inlet `k` of instance `j`; its reject outlet is
     left unconnected (Pd's `error:` line has no counterpart).
   - p278q is exactly this for `n = 3`, `S = 0`, one inlet: its lines equal Pd's `clone` on p278b's messages and
     p278d's `all 4`.
4. For each outlet `o` and instance `j`, `[list prepend S+j]` from instance `j`'s outlet `o`, all of them wired to one
   `outlet` object `o` at increasing x. `clone_out_anything` (`g_clone.c:167-179`) emits a list, number first: for a
   list, a float or a bang that is `list prepend` exactly (p278p `OUT: 1 3 4`, `OUT: 1 5`, `OUT: 1`); a symbol
   (`OUT: 1 hi`) and a selector message (`OUT: 1 foo 2`) are the open cases (section 5): CL1 measures what `list
   prepend` makes of them in pdlang and either matches or refuses an instance outlet that can send them.
5. The closing `#X restore x y pd` of the clone box.

As built (CL1, `pdtree/clone.rs` `router`), the box order is the `inlet`s, the `n` instances, then the routers and the
outlets, and the router per inlet has one more stage between `[route all]` and `[t a ... a]`, its `all` path
(`clone::Paths`, the same for every inlet). `[route all]` sends what follows `all` on: a bare `all` as an empty list,
which Pd's `clone_in_this` drops, `all bang` (with or without arguments) as a bang and `all list` as an empty list,
which Pd sends to every instance. The path is one of two, chosen from every source wired to the clone:

- a `[route bang]`, its reject outlet into the trigger, when a message box wired to the clone sends a bare `all` (or a
  one-atom message holding a `$`) or any other box is wired to it: it drops the bare `all`, and with it `all bang ...`
  and `all list`, which are refused by name from a message box;
- else nothing: `[route all]`'s first outlet straight into the trigger, which passes the bang and the empty list as
  Pd sends them (p376a_all). `all bang 5` leaves `[route all]` as `bang 5`, which the trigger, as every box in the pd
  modes, takes as a bang: Pd's `pd_typedmess` (`src/m_class.c`) calls a box's bang method without the arguments, and
  the control layer does the same at each box it delivers a message to (p376f_allargs, and p376h_reflist, where
  `all list` beside it stays the empty list Pd sends).

The reject outlet of `[route all]` feeds `[route S ... S+n-1]`, whose outlet `j` goes into instance
`j`. `<n> float 5` and `all float 5` reach the instance as the float 5, as in Pd: a `route` case's message led by
`float` is the float its receiver's float method takes (`pd_typedmess`, `src/m_class.c`). The outlet proxy is `[list prepend S+j]` as in item 4: a symbol (`OUT: 1 hi`) and a selector message (`OUT: 1 foo 2`)
match libpd (p369p_outproxy), so no instance outlet is refused. A message into a canvas that holds a clone (`;
pd-sub loadbang`) loadbangs the instances again in Pd's order (p369s_canvaslb).

Fan-out order at the clone's outlet is the order of the parent's connections from the box (p278g `OUT0` before
`OUTB`): flattening a sub-canvas's `outlet` keeps the order of the parent's connects.

### 3.6 The round-robin phase (CL2, as built)

Pd keeps one phase per clone, shared by all its inlets, starting at n-1 (`g_clone.c:707`). `next` adds 1, 0 past
n-1, stores it, then does as `this` (`:105-111`); `this` sends its atoms to that inlet of instance `phase` (an index
0..n-1, not shifted by `-s`), a leading symbol as the selector, else as a list, and nothing with no atom (`:91-103`);
`set f` stores `(int)f`, 0 outside 0..n-1, and sends nothing (`:113-119`); `all` sets the phase to each instance in
turn and restores it (`:121-130`).

The router builds the phase when a message box wired to the clone sends `next`, `this` or `set` (`clone::sends_phase`),
and when any other box is wired to it (an `[r]`, a `[t a]`, a float atom: what it sends is known only at run time); a
clone fed only by message boxes that send none of them, or by nothing, has no phase. The phase's boxes follow all the
others, so a clone without one expands as in CL1, box for box. Its boxes
(`clone::phase_boxes`):

- one for the clone: `[f n-1]` -> `[+ 1]` -> `[mod n]` (`next`'s step) into `[t f f]`, which stores the new phase in
  the `[f]` and in a second `[f n-1]`, the phase a `this` reads; `set`'s value into `[t f]` (`set 1 2` its first atom;
  a bare `set` is refused, as Pd posts "Bad arguments" for it and keeps the phase) -> `[i]` (Pd's `(int)`, toward 0)
  -> `[moses 0]` -> `[moses n]`, the two out-of-range outlets into `[* 0]`, then into the same `[t f f]`; `[f -1]`;
  the second `[f]` and the `[f -1]` into one `[== j]` per instance;
- per inlet: `[route next this set]` between the inlet and its `[route all]` (which its reject outlet feeds, so
  every other message is routed as in CL1); `next` into `[t a b]` (the step on the right outlet, first, then the
  message as `this`); `this` (and `next` after its step) through the phase's path into `[t a b]`: the path is one of
  the two of `all`'s (3.2), chosen in the same way from `next` and `this` (a `[route bang]` that drops a bare `next`
  or `this`, an empty list; or nothing);
  the `[t a b]`'s right outlet bangs the second `[f]` (each `[== j]` opens or closes its spigots) and its left
  outlet feeds one `[spigot]` per instance, each set by its `[== j]`; spigot `j` into `[t a b]`, whose right outlet
  bangs the `[f -1]` (every spigot of every inlet closed) and whose left outlet feeds that inlet of instance `j`.

The phase is held in the two cells; the spigots pass a message to its instance as `route` sent it (`this foo 2` as
the selector `foo`, `this symbol hi` as `symbol hi`, `this 3` as a list), the same message `clone_in_this` sends; a
`[list prepend <phase>]` into the numbered `[route]` would have made a list of a symbol message (`symbol hi` into
`list prepend` is the list `hi`). A message box wired to the clone of `next bang`, `this bang` or a bare `next list` /
`this list` is refused while the phase's path drops, and one of `set` of a
symbol always (section 2).

`clone_in_this` reads the phase once, before it sends, so a `next` or `set` that the instance sends back into its own
clone (through `[s]`, a box inside the instance, any inlet) moves the phase for the next message only. The spigots
are set from the phase when a `this` starts, not when the phase moves, and all closed when one passes, before its
message reaches the instance: the fan-out still running after that instance returns finds every spigot closed, and a
`this` that the instance starts (a fed-back `next`) sets them again for its own fan-out. Spigots set as the phase
moves would send the outer message to a second instance whenever a fed-back method opened one the fan-out had still
to pass.

Measured: the rows p369e_nextthis (`next 1`, `this 3`, `set 5`), p369u_phase and p369v_start (the probes of 1.3),
p369w_two (`clone p369_two 2`: `next` into the left inlet, `next` and `this` into the right, `set` into either: one
phase), p369x_lbnext (a loadbang's `next 1, next 2, this 3`), p369y_recv (`next`, `this`, `set`, a numbered message,
`all` and `this foo 7` from message boxes into `[s cmd]`, the clone fed by `[r cmd]` alone), p369z_trig (the same
methods and `next symbol hi` through a `[t a]`) and p369z_lbtrig (a loadbang's `next 1, next 2, this 3, set 0, this 4`
through a `[t a]`), p374a_self (`clone p369_c 3` fed by `[r cmd]`, instance 0's output into `[route 0]` -> `[next 8(`
-> `[s cmd]`; `next 1`, `this 7`, `this 9`: Pd sends `1` to instance 0 alone, `8` to instance 1, then `7` and `9` to
instance 1) and p374b_selfset (the same loop sending `set 2`; `next 1`, `this 7`, `next 9`, `this 4`) are exact and
line-exact vs libpd in both pd modes. The host-event rows build on the run-time queue (`dev route`: `route: queue`,
`static: static`), p369x_lbnext and p369z_lbtrig on the static loadbang schedule (`route: static`).

The bang-led forms, measured: p376a_all (`all bang`, `all list`, `all 4`, `all list 7 8`, `all symbol hi`; `all`'s
path passes), p376f_allargs (`all bang 5`, `all bang`, `all 3`, `all foo 2`), p376b_phase (`next bang 5`, `this bang
3`, `next bang`, `next 2`, `this symbol x`), p376g_phlist (`next list`, `this list`, `next bang`, `this bang`, `next
1`, `this list 4`), p376c_two (`clone p376_k2 2`, both paths into both inlets), p376d_lb (a loadbang's `all list, all
4, next bang, this bang 3, this 5`, on the static loadbang schedule) and p376h_reflist (a loadbang's `all bang 5, all
list`) are exact and line-exact vs libpd in both pd modes, each path passing; p376e_refall (`all, all list`) is
refused by name.

Not built: the methods the expansion does not build (`fwd`, `resize`, a bare `set`, `set <symbol>`, and the bang-led
forms a path cannot tell apart: `all bang` / `next bang` / `this bang` and a bare `all list` / `next list` / `this
list` on a path that drops) are refused only from a message box wired to the
clone; from any other source (a `[r]`, a `[t a]`, a message made at run time) they compile with no refusal (`fwd`,
`resize` and an unknown selector are dropped by the numbered `[route]`'s unconnected reject outlet; with such a source
both paths drop, so `all bang`, `next bang`, `this bang` and a bare `all list` / `next list` / `this list` are dropped
by a `[route bang]`; a bare `set` or `set <symbol>` is taken as `set 0`, where Pd posts "Bad arguments" and keeps the
phase).

### 3.3 `$` and arguments

The clone box's own arguments are resolved by the parent's `Expander` like any object's (`new_raw`), so `clone else/x 256
\$0-buf \$0` (grain.live~) reaches the instance as plain atoms. `$1 = start + j`; with `-x` there is no instance number
(p278h B). `$0` is one per instance (`++counter` per `expand` call, p278i): pdlang's counter is hvcc's
(1001 for the root), not Pd's (1003 in p278i), which is observable only when a `$0` is printed; the router's
generated objects are written directly, not re-expanded, so they do not take a counter value and the `$0` of everything
after the clone is as after `n` plain abstractions.

### 3.4 Order

- Messages: `all` visits instances 0..n-1 (the trigger's right-to-left order, p278d); each instance's output is
  delivered before the next instance is visited (depth first, p278d/p278g), which is how pdlang's static control
  schedule already runs a chain of `trigger`s.
- Loadbang: the instances are sub-canvases inlined at the clone box's position in file order, which is the order an
  ordinary abstraction gets (p278o equals p278f: instance loadbangs before the parent's). CL1 checks that pdlang's order
  for a plain abstraction equals libpd's on p278o and then that p278f has the same trace.
- DSP (CL4, as built): Pd runs instance `j`'s DSP chain from `canvas_dodsp` in the order j = 0..n-1 (`:562`), copies
  instance 0's output into the clone's outlet and adds each later instance's to it (`dsp_add_plus`, `:573-597`): the
  sum is ((x0 + x1) + x2) .... A sum of floats is not associative, so the expansion does not fan the instances' outlets
  into one `outlet~` (whose sum order is pdlang's, not Pd's) but chains `[+~]` boxes in instance order: instance 0 and 1
  into the first, the sum so far and each next instance into the next, the last into the `outlet~` (one instance:
  straight into it). Measured on Pd itself, `osc~ 441` into three `*~ $1` -> `*~ 0.1` -> `lop~ 3000` instances: the
  clone vs the same three abstractions in a `[pd]` fanned into one `outlet~` is 147.78 dB in either connection order,
  vs that `[+~]` chain inf; pdlang renders the clone (`p378a_osc3`) exact vs libpd in both pd modes.

### 3.5 The signal case

As built (CL4): the abstraction's port kinds come from its `inlet` / `inlet~` / `outlet` / `outlet~` objects in Pd's
port order (`canvas_lets` counts both kinds together; `clone::port_kinds`), and `clone::router` takes them. A signal
inlet `k` of the clone is an `inlet~` wired to inlet `k` of every instance, with no router box (`g_clone.c:558`:
`tempio[i] = sp[i]`, p278j); a signal outlet is the `[+~]` chain of 3.4 into an `outlet~` (p278j: 3.0 = 1 + 2); the
control ports keep the router of 3.2 and 3.6, numbered among the signal ones by x as Pd numbers them, and only a
control inlet's sources are read for the phase, the paths, the refusals and the `clone-run-time-source` warning (a
signal source such as an `osc~` into a signal inlet is none of them). Rows, each exact vs libpd in both pd modes:
`p369j_sig2` (p278j), `p378a_osc3` (three instances), `p378b_two` (two signal inlets and outlets), `p378c_mixed` (a
signal and a control inlet, trace too), `p378d_one` (one instance), `p378f_block` (a clone in a `block~ 128` canvas,
and one of an abstraction holding its own `block~ 128`).

A message into a signal inlet: Pd's clone inlet is a signal inlet (`inlet_new` with `&s_signal`, `:678`), so a float
sets the signal the instances get while no signal is wired to it (`inlet_float`, src/m_obj.c), and every other message
is forwarded to the inlet's control methods (`inlet_fwd`, `clone_in_fwd`), where it reaches an instance's own signal
inlet, which takes no message the instance's signal graph reads. pdlang carries the message through the sub-patch's
`inlet~` the same way: `p378e_float` (a `0.5`, 1.5 out of two instances; and beside a wired `osc~`, which wins) is exact,
and a probe of `1 0.5`, `all 0.5` and a bang into a signal inlet renders the same audio as Pd (a bang makes Pd post
"clone: no instance number in message"). A message an instance sends through its `outlet~` stays refused, as through
any sub-patch's `outlet~` (`control: `outlet~` ...: a message through a signal sub-patch's `inlet~` / `outlet~` is not
lowered (only its signal connections are)`, `p378h_outmsg`).

### 3.7 Scale (CL3, as measured)

No lowering change: the expansion of 3.2 to 3.5 holds at 50 and 256 instances. Rows (`tests/cases/clone.mk`), each exact
vs libpd in both pd modes, the print trace too:

- `p379a_g50`: `osc~ 220` into `clone -s 1 p379_gr 50`, each instance freeze~'s and the grain abstractions' shape: its
  input recorded into its own `table $0-buf 1024` by a `tabwrite~` that a `loadbang` -> `metro 100` restarts, played
  back by `phasor~ 2` -> `*~ 1024` -> `tabread~ $0-buf`, scaled by `*~ $1`; built on the run-time queue (`dev route`:
  `route: queue`, one timer per instance).
- `p379c_g256`: the same body at 256 instances, a `[t b]` in the `metro`'s place (each table recorded once).
- `p379d_own`: `clone -s 1 p379_own 4`, each instance recording `*~ $1` of the input into its own `$0-buf` and playing
  it back unscaled. Pd's render of the same body with one table name shared by the instances in place of `$0-buf` has
  1.600 times the RMS (instance 4's recording, read 4 times, 16 against 1 + 2 + 3 + 4 = 10), so the exact match is of
  four distinct tables. pdlang refuses the shared-name form in both pd modes: `tabwrite~` is lowered only as the one
  writer of a table (`` `tabwrite~` (object 3): pdlang lowers `tabwrite~` in libpd and pdlang mode only as the one
  writer of a table its readers read before it in Pd's DSP order: table `...` has 4 writers ``).
- `p379b_nest`: a clone inside a clone: a loadbang's `all 10` into `clone p379_out 3`, each instance sending `all <10 +
  $1>` into its own `clone p379_in 2 $1` (`[+ $1]` -> `[* $2]`); the static loadbang schedule, 6 lines.
- `p379e_m256`: p379a at 256 instances, a `metro` each (the queue's dispatch targets, below).
- refused, with its `tests/deviations.tsv` line: `p379f_saved` (3.8).

Compile cost (a release build, the CPU seconds of `pdlang -fcompat=<mode> -c` at the default `-O2`, user plus system;
the context size is `pdlang_ctx_size()`):

| Body | Instances | Mode | CPU s | `.text` bytes | ctx bytes |
|---|---|---|---|---|---|
| `metro` (`p379_gr`) | 50 | libpd | 0.76 | 86432 | 242304 |
| `metro` (`p379_gr`) | 50 | pdlang | 0.99 | 148528 | 242320 |
| `[t b]` (`p379_gl`) | 50 | libpd | 0.55 | 65020 | 232112 |
| `[t b]` (`p379_gl`) | 50 | pdlang | 0.75 | 124852 | 232128 |
| `[t b]` (`p379_gl`) | 128 | libpd | 2.64 | 143508 | 594032 |
| `[t b]` (`p379_gl`) | 128 | pdlang | 2.56 | 145464 | 594048 |
| `[t b]` (`p379_gl`) | 256 | libpd | 12.71 | 278500 | 1187952 |
| `[t b]` (`p379_gl`) | 256 | pdlang | 12.52 | 279176 | 1187968 |
| `metro` (`p379_gr`, `p379e_m256`) | 256 | libpd | 14.13 | 385384 | 1240176 |
| `metro` (`p379_gr`, `p379e_m256`) | 256 | pdlang | 13.77 | 399644 | 1240192 |

An instance of the `[t b]` body takes 4640 bytes of context (its 4096-byte table and 544 bytes); its `metro` adds about
204 bytes of queue state. The compile time is not the expansion's or the queue's: `dev route`, which builds the control
plan and the queue, takes 0.22 s at 256 instances (0.51 s for the 256 metros), and `-O0` takes 11.8 s, about
`-O2`'s. It is the tables': the same 256 instances with no table, `tabwrite~` or `tabread~` (`inlet~` -> `*~ $1` ->
`outlet~`, `phasor~ 2` -> `*~ 1024` into its right inlet) compile in 0.20 s, with the `tabwrite~` alone in 5.7 s, with
the writer and the reader in 12.7 s. Each stack sample of the compile is in the lowering's table resolution:
`table_of_skip` (`crates/pdlang-codegen/src/lower/eval/tabsig.rs`), run for each table reader and writer, calls
`pd_dsp_order_tab` (`lower/delay.rs`), Pd's DSP sort of the whole patch, again each time, and the sort finds each node
with `Patch::node` (`crates/pdlang-front/src/pdparse.rs`), a linear scan: the time grows about 4.8 times from 128 to
256 instances. The 256-metro compile spends the same time there.

The lowering now sorts once per patch (`DspWalkScope`, `lower/delay.rs`, opened by `build_graph_module_inner`) and
`Patch::node` binary-searches the nodes, scanning only on a miss; the objects are byte for byte the same. CPU seconds
after that change, the table's rows above being before it:

| Patch | libpd | pdlang |
|---|---|---|
| `p379a_g50` | 0.62 | 0.84 |
| `p379c_g256` | 3.17 | 3.01 |
| `p379e_m256` | 4.53 | 4.16 |

What is left of `p379c_g256`'s 3 s is LLVM's (a host profile of the compile has its top symbols in register
allocation, alias analysis, scheduling and dead-store elimination, the lowering's about none of them; `-O0` takes
2.4 s, `-O1` 5.5 s): a faster compile needs smaller IR, which changes the object.

The run-time queue's dispatch targets: each instance's `metro` takes one (one delay and its bang shape, `QSim::target`,
`crates/pdlang-control/src/control/qsim.rs`), and the patch one more: `dev queue-diag` builds the queue up to 1023
instances (`queue: OK targets 1024`, both pd modes) and refuses 1024 at an instance's `metro` with "the run-time control
queue would need more than 1024 dispatch targets ..." (`MAX_QUEUE_TARGETS`, `control/params.rs`). The `[t b]` body takes
none (its loadbang message runs at init). So a clone's timers count against the queue's 1024 targets:
`docs/DESIGN-compat.md` "Static capacities", `queue-targets-cap`. No table or context is sized by that bound: a target
costs only what its patch uses: at 256 instances the `metro` body has 417 bytes more `.text` (libpd mode) and 204 bytes
more context per instance than the `[t b]` body.

### 3.8 A saved clone's `#A set` / `#A saved` records (CL3b, as built)

What Pd does. `clone_save` (`g_clone.c:326-357`) writes, after the clone's `#X obj` record, for each instance `i` with
state, `#A set i;` and the instance's `savestate` records (`#A saved <atoms>;`, `canvas_statesavers_doit`), and after
the last of them `#A set <n-1>;`. When the file is read, `#A` is bound to the clone once it is made; `#A set f` is
`clone_set`, `phase = (int)f` with no bound check (`:320-324`), and `#A saved ...` is `clone_saved`, which sends
`saved` to instance `phase`'s canvas when `0 <= phase < n` and drops it otherwise, with no post (`:360-367`). The
canvas's `saved` method (`canvas_saved`, src/g_readwrite.c:80-88) gives the atoms to every `savestate` of the instance's
canvas and of its sub-patches that are not abstractions, as for a plain abstraction instance. The phase starts at
`n-1` (`:707`), so a `#A saved` with no `#A set` before it restores the last instance. The phase is also the round-robin
phase of `next` / `this` (3.6, `x_phase`), so the last `#A set` stays the phase at run time: Pd's own saves end at
`n-1`, the phase a clone starts with, but a hand-written file need not. A phase outside `0..n-1` sends `this` to
instance 0 and `next` to instance 0 (`clone_in_this`, `clone_in_next`, `:91-112`), which no phase inside the range does
(for `n` of 2 or more).

Measured, in libpd, before the lowering: `p379f_saved` (`clone p379_ss 3`, each instance a `savestate` into `[print
got$1]`, followed by `#A set 0; #A saved 5 a; #A set 2; #A saved 7; #A set 2;`): Pd prints `got0: 5 a`, then `got2: 7`;
pdlang refused each `#A saved` record in both pd modes, as sent to "a `clone` made after the last abstraction instance,
which has no `saved` method" (wrong for `clone`, whose class has a `saved` method, `:759`). A file with `#A set 0` after
`clone p369_c 3` and no `#A saved`, a loadbang's `next 1, next 2, this 3` into the clone: Pd starts the round robin at
instance 1 (`OUT: 1 1 1`, `OUT: 2 2 2`, `OUT: 2 2 3`); pdlang dropped the record with no diagnostic and started at
instance 0 (`OUT: 0 0 1`, ...), a silent difference.

The lowering, in `crates/pdlang-front/src/pdtree/saved.rs`, `pdtree/clone.rs` and the `clone` expansion of
`crates/pdlang-front/src/pdtree.rs` (`Expander::clone_box`), no control or codegen change:

1. `saved_records` binds a `clone` box as `Bound::Clone { rec, n, phase }`, `n` read with `clone::read` from the box's
   atoms as `clone_box` reads them (a box `clone::read` refuses binds `n` 0; Pd's empty `clone`, no argument, binds
   nothing, as `clone_new` returns before it binds `#A`, from the source), `phase` `n-1`. Under it, an `#A set f`
   sets `phase` to `f` read as Pd's binary32 float and truncated toward zero (C's `(int)`: `-0.5` is 0, `2.9` is 2),
   and is dropped from
   the file's text with the `#A saved` records (`Saved::records`); an `#A saved` record is kept for `(rec, phase)`
   when `phase` is in `0..n-1` (`Saved::by_clone`, beside `by_box`) and dropped, with no diagnostic, outside it; a
   record holding a `$` stays refused, as an instance's is. The phase after the file's last `#A set` is kept with the
   box (`Saved::clone_phase`).
2. `clone_box` takes the clone's records (`Saved::take_clone`) and, for instance `j`, calls `saved::set_next` with
   the records of `(rec, j)` before `instance_of` and `saved::take_next` after it, as the plain instance branch of
   `Expander::expand` does: the instance's `savestate` boxes get them and `desugar::savestate` replays them at load,
   in instance order (Pd sends them while the file is read, before any loadbang). Pd sends them in file order, so a
   record for an instance after one for a later instance (a hand-written file: Pd's own saves are in instance order)
   is refused by name: "`#A saved` record: it restores instance J of its `clone` after a record restored instance K;
   Pd sends the records in file order, pdlang in instance order (the order Pd saves them in), so the record is
   refused" (measured: `#A set 1; #A saved 4; #A set 0; #A saved 3 c;` prints `got1: 4` before `got0: 3 c` in Pd,
   the other order in pdlang before the refusal).
3. The phase: the phase Pd holds once the file is read is the start of the phase's two cells (3.6), read only where
   the clone has a phase path (`clone::sends_phase`): `clone::Cells::of(n, phase)`, the `[f]` `next` steps from and
   the `[f]` a `this` reads; `n-1` (no `#A set`) builds the cells as before. A phase outside `0..n-1` is modelled, not
   refused as the design had it: from such a phase `clone_in_this` sends to instance 0 and `clone_in_next` steps to
   instance 0 (`:91-112`), one rule whatever the phase, which a step cell of `n-1` and a read cell of 0 build (a
   `this` first, then `next`, measured both ways: rows `p383f_out`, `p383g_neg`). Without a phase path the phase is
   not observable and is dropped.
4. An `#A set` whose argument is not a float (`clone_set` is an `A_FLOAT` method) is refused by name: "clone: an `#A
   set` record needs a number (`X` here): Pd posts "bad arguments for message 'set' to object 'clone'" and keeps the
   phase" (`(no atom here)` for a bare `#A set`). Measured for `#A set foo`: Pd posts that error, then sends the next
   `#A saved` to instance n-1.

The text that went: the clone's "`#A saved` record: Pd sends it to a `clone` made after the last abstraction instance,
which has no `saved` method, so the record is refused" (an array's, a `text define`'s and a `scalar define`'s stay).
hvcc mode reads no record (`hvcc_mode_reads_no_saved_record`) and keeps its `clone` refusal. Rows (`tests/cases/clone.mk`,
`tests/patches/clone/`), each exact and line-exact vs libpd in both pd modes: `p379f_saved` (its deviations lines gone);
`p383a_noset` (an `#A saved` with no `#A set`: `got2: 9 b`), `p383b_past` (`#A set -0.5`, `5`, `1`, `-1`, `2.9`: the
records at 5 and -1 dropped, `got0: 3 c`, `got1: 4`, `got2: 2`), `p383c_set0` (a final `#A set 0` and a loadbang's `next
1, next 2, this 3`: `OUT: 1 1 1`, `OUT: 2 2 2`, `OUT: 2 2 3`), `p383d_frac` (`#A set 1.7`: instances 2, 0, 0),
`p383e_abs` (`clone p379_ss $1` in the abstraction `p383_hold`, read as `p383_hold 3` and `p383_hold 2`: `got1: symbol
x`, `got2: symbol y`, then `got1: symbol x`, the phase 2 past the second clone), `p383f_out` and `p383g_neg` (`#A set 7`
and `#A set -2` on 3 instances, a loadbang's `this 3, next 1, this 2, next 4, this 5`: instances 0, 0, 0, 1, 1).
Refused by name in both pd modes, each with its deviations lines: `p383h_dollar` (a record holding a `$`), `p383i_setsym`
(`#A set foo`), `p383j_order` (records out of instance order).

## 4. (d) Build plan

Each step is built and checked on its own. Probe rows come from `p278*` (the `p278` rows stay as the measurement). A probe a step copies
from them runs from its own `loadbang` / `metro` / host events, so it goes in the compliance suite (`AGENTS.md`
section 6): its patch in `tests/patches/<family>/`, its host events in `tests/patches/<family>/<patch>.events`, its
rows in `tests/cases/<family>.mk`; `harness/testdata/<topic>/` holds only what a corpus, gate leg, self-test or the
`pdref` tier reads (`AGENTS.md` section 3). A step's trace gate is
`tests/tools/plibpd.py` in both pd modes with the Pd and pdlang print traces line-exact except Pd's `error:` lines (dropped by
the by-value compare; the deviation is registered in `docs/DESIGN-compat.md`). Every step: `cargo fmt`, clippy, `bash
ci/gate.sh quick`, and for a step that changes `crates/**` the hvcc irdiff is skipped only if hvcc mode's IR cannot move:
every change is behind `builtin_first`, so the step states `differing-outside-new=0` for its own rows.

| Step | Content | Owned files | Probe rows | Definition of Done |
|---|---|---|---|---|
| CL0 (done) | prerequisite (3.1): lower `list prepend <n>` (creation arguments after the sub-selector, as Pd's `list_prepend_new` does) in `libpd` / `pdlang` mode on the static path and on the run-time queue, host-fed; then measure that a host-fed `[route all]`, `[t a a a]` and `[route 0 1 2]` lower (p278q's router) | `crates/pdlang-control/src/control/expand.rs` and the queue / static lowering files the step names after `ci/where.sh list`, tests, the p279 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj`), `docs/STATUS.md` / `docs/OBJECTS.md` / `docs/FORMS.md` / `crates/pdlang-front/data/vanilla-0.56-5.tsv` rows of `list prepend` | `list prepend 1`, `list prepend 0 1` and a host-fed one with a list, a float, a bang, a symbol and a selector message, each compared with libpd (line-exact, inf dB); p278q with its abstraction runs on the pdlang side; hvcc mode keeps its refusal text (`differing-outside-new=0`); the rows of the three status files move together. Measured: 15 p279 rows (now `tests/cases/vanobj.mk`), each inf dB and line-exact vs libpd in both pd modes (563 of 563 vanilla-object rows, 548 before), p279h = p278q's router with its abstraction; no shape refused; a run-time right inlet is refused by name (`docs/DESIGN-control-runtime.md` section 85) |
| CL1 (done; rows in `tests/cases/clone.mk` and `tests/patches/clone/`, not `vanobj`: the p369 family, from p278a, b, c, d, f, g, h, i, n, o, p, r, with p278e and p278m refused by name; each row exact and trace vs libpd in both pd modes, the `error:` lines of b, c, n and r excepted (`docs/DESIGN-compat.md`, `clone-errors`, `clone-fraction`); a clone of 256 instances of a 40-box abstraction compiles in both pd modes) | control-only core (after CL0): the flags `-s`, `-x`, both argument orders, leading-number routing, `all`, the outlet proxy, `vis` dropped; the refusals of section 2 with their texts; the kind-per-port helper | `crates/pdlang-front/src/pdtree.rs` (the branch and the `instance` split), a new `crates/pdlang-front/src/pdtree/clone.rs` for the parsing and the router text if the file grows, their unit tests, the step's rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj`) | p278a, b (its non-error lines), c, d, f, g, h, i, n, o, p, q, r | each row compiles in `libpd` and `pdlang` mode and its trace equals libpd's (rows with an `error:` line: only those lines differ, listed); a refused form gives its text; hvcc mode still refuses `clone` with today's text; the `clone` rows of `docs/STATUS.md`, `docs/OBJECTS.md` and `crates/pdlang-front/data/vanilla-0.56-5.tsv` move together |
| CL2 (done; 3.6: the phase as a `[f]` / `[+ 1]` / `[mod n]` cell and a spigot per instance and inlet in place of the leading-number router; rows in `tests/cases/clone.mk`: p369e_nextthis, p369u_phase, p369v_start, p369w_two, p369x_lbnext, each exact and trace vs libpd in both pd modes, no deviation) | `next`, `this`, `set`: the phase as a `[f]` / `[+ 1]` / `[mod n]` cell, `this` and `next` feeding the leading-number router; `all` keeps the phase (`:122-129`); `fwd` stays refused | `pdtree/clone.rs`, tests, the step's rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj`) | p278e | the p278e trace line-exact; `set` out of range is phase 0; a `next` after an `all` continues from the old phase (a new row) |
| CL3 (done; 3.7: rows only, no lowering change; the p379 family in `tests/cases/clone.mk`: `p379a_g50`, `p379b_nest`, `p379c_g256`, `p379d_own`, `p379e_m256`, each exact and trace vs libpd in both pd modes, `p379f_saved` refused; compile time and context size at 50, 128 and 256 instances measured, the queue's 1024 dispatch targets written in `docs/DESIGN-compat.md` "Static capacities" (`queue-targets-cap`)) | scale: `n` 50 and 256 with a real abstraction body (freeze~'s and the grain ones' shape), per-instance `\$0-name` tables (send / receive: `p369i_dollar0`), a clone inside a clone | `tests/cases/clone.mk`, `tests/patches/clone/`, `docs/DESIGN-clone.md` section 5 numbers | new rows | compile time and context size at 256 instances measured and reported (the cap, if any, written in `docs/DESIGN-compat.md` "Static capacities"); `$0-` names are distinct per instance |
| CL3b (done; 3.8: the records bound and replayed in `pdtree/saved.rs`, the start phase in `pdtree/clone.rs`'s cells, no control or codegen change; `p379f_saved` and the `p383` rows exact and trace vs libpd in both pd modes, `p383h`, `p383i`, `p383j` refused by name; a phase outside the instances modelled, not refused; hvcc mode unchanged) | state: a saved clone's `#A set <i>` / `#A saved <atoms>` records reach the instances' `savestate` boxes, and the last `#A set` the phase (3.8) | `crates/pdlang-front/src/pdtree/saved.rs`, the `clone` expansion in `crates/pdlang-front/src/pdtree.rs` (`Expander::clone_box`), `pdtree/savestate_tests.rs`, the rows (`tests/cases/clone.mk`, `tests/patches/clone/`) | `p379f_saved` and the rows 3.8 lists | `p379f_saved` exact and trace vs libpd in both pd modes, its deviations lines gone; the new rows of 3.8 exact, or refused with their texts; hvcc mode keeps its refusal |
| CL4 (done; 3.4, 3.5: an `inlet~` into every instance and a `[+~]` chain in instance order into an `outlet~`, in `pdtree/clone.rs` alone, no lowering change; rows `p369j_sig2` and `p378a` to `p378f` in `tests/cases/clone.mk`, each exact vs libpd in both pd modes, `p378g_multi` (`-d`) and `p378h_outmsg` refused) | signal abstractions: the inlet fan-out and outlet sum, `-s`, DSP order | `pdtree/clone.rs` (signal ports), the lowering only if the fan-in sum order needs it (`crates/pdlang-codegen/src/lower/**`, named by the step after measuring), tests, the step's rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj`) | p278j, plus a two-`inlet~` abstraction and one with a control and a signal inlet | the audio of every row >= 90 dB against libpd in both modes (p278j is exact: 3.0); a refused `-d`/`-di`/`-do` gives its text |
| CL5 | not a build step: a decision on a run-time `resize` (14 of 18 ELSE users) and on multichannel (12 of 18): both need a design the static ABI does not have (a declared capacity with a run-time active count; multichannel signals) | - | - | - |

## 5. (e) Risks and refusal texts

Refusal texts (new, pd modes only; the first line of each is the clang-style diagnostic the driver renders, naming the
box as the existing refusals do):

- `clone: the flag `-d` (multichannel signals) is not lowered by pdlang` (also `-di`, `-do`)
- `clone: a message `resize` to a clone is not lowered by pdlang: the number of instances is fixed when the patch is loaded`
- `clone: a message `fwd` to a clone is not lowered by pdlang`
- `clone: the number of instances must be an integer of 1 or more, written in the patch (`X` here)`
- `clone: abstraction `NAME` was not found: ...` / `clone: `NAME` is not an abstraction but a built-in class: ...`
  (each quoting Pd's post: `clone: can't create subpatch` / `can't clone '%s' because it's not an abstraction`,
  `g_clone.c:191,197`)
- as built, no refusal for an abstraction with no inlet: CL1 builds Pd's fake inlet (`:683`)
- on a path that drops (3.2, 3.6): `clone: a message `all bang` to a clone is not lowered by pdlang: the expansion
  cannot tell it from a bare `all`, which vanilla Pd drops` (also `all list`; `all bang 5` as `all bang`)
- as built (CL2), `next`, `this` and `set` are lowered (3.6), and refused only, on a path that drops, as `clone: a
  message `next bang` to a clone is not lowered by pdlang: the expansion cannot tell it from a bare `next`, for which
  vanilla Pd sends nothing` (also `this bang`, `next list`, `this list`), and as
  `clone: a message `set` with a symbol argument to a clone is not
  lowered by pdlang: vanilla Pd posts "Bad arguments for message 'set' to object 'clone-inlet'" and keeps the phase`
  (for a bare `set`, `with no argument` in place of `with a symbol argument`)
- `clone: the first instance number (`-s X`) must be an integer from 0 to 16777216, written in the patch`
- as built (CL4), no refusal for a signal inlet or outlet (3.5); a message an instance sends through its `outlet~` is
  the lowering's refusal of a message through a sub-patch's `outlet~`, not a `clone` text

Each is a positioned loader diagnostic (class `clone`; the box, or for a message the message box wired to the
clone), pinned by `crates/pdlang-front/src/pdtree/clone/tests.rs`.

hvcc mode stays refused (as built, its text is the run-time control queue's, not `B50_NOT_LOWERED`).

The warning of a clone with a box other than a message box wired to it (section 2; name `clone-run-time-source`,
placed at the clone box's class, once per box however many instances of its abstraction are loaded, obeying `-W` /
`-Wno-` / `-Werror=`):

- `` `clone NAME N` takes messages known only at run time from `r cx` (line 5): pdlang drops `fwd` and `resize`, and a
  `bang` or a bare `list` after `all`, `next` or `this` (vanilla Pd forwards, resizes or sends the bang), and reads a
  bare `set` or `set symbol ...` as phase 0 (Pd keeps the phase) `` (each such box as written, with its line, comma
  separated)

It names what a print trace of such a clone (a `[t a]` fed a loadbang message box) differs by from libpd's, measured
in libpd mode: `fwd 1 5` and `resize 1` are dropped (Pd resizes to one instance, so its `2 30` is out of range); `all
bang`, `next bang`, `this bang`, `next list` and `this list` reach no instance (a `next` still steps the phase), where
Pd sends each instance, or the phase's, a bang; a bare `set` and `set symbol x` set the phase to 0 (`[t f]` reads them
as 0), where Pd posts "bad arguments for message 'set' to object 'clone-inlet'" and keeps it. `set foo` and `set foo 1`
keep the phase as Pd does: `[t f]` drops a message it cannot convert, posting `trigger: generic messages can only be
converted to 'b' or 'a'` where Pd posts the bad-arguments line, so the warning does not name them.

Risks:

1. Silent drops. A message the router rejects (a number out of range, a selector other than `all`) is dropped; Pd posts
   an `error:` line and also drops it (p278b). The clone methods Pd acts on are refused where a message box wired to
   the clone holds them; a patch that sends them from another box (a `resize` built at run time: 14 of the 18 ELSE
   users send one) builds with the `clone-run-time-source` warning above and runs with what the warning names.
2. The out-proxy for a symbol or a selector (p278p): `list prepend` may make `[n symbol hi]` where Pd makes `[n hi]`. CL1
   measures it in both pd modes before it claims the row.
3. Size. `n x (the abstraction's boxes)` plus 2n router objects per inlet: 256 x ~40 boxes is ~10k boxes for grain.live~.
   `docs/DESIGN-compat.md` "Static capacities" and the compile time are the CL3 measurement. CL1 measured one point:
   a host-fed `clone` of 256 instances of a 40-box control abstraction (an `inlet`, 19 `[+ $1]` -> `[f]` pairs, an
   `outlet`; 10759 boxes in the clone's sub-patch) compiles at `-O2` in about 7 s of CPU and 230 MB in either pd mode,
   with a context of 49264 bytes (`libpd`) / 49280 (`pdlang`) and about 195k lines of IR. CL3 measured the signal
   body of 3.7 (a 1024-point table recorded and read per instance): 0.55 s / 232 KB of context at 50 instances, 2.6 s /
   594 KB at 128, 12.5-12.7 s / 1.19 MB at 256 in either pd mode, the time in the lowering's per-table DSP sort; with
   the sort once per patch, 3.0-3.2 s at 256, the rest LLVM's (3.7); the same instances with no table compile in 0.2 s.
   Two capacities bound a clone: the queue's 1024 dispatch targets, one per instance's timer (1023 instances with a
   `metro` each build, 1024 are refused; `p379e_m256`'s 256 build in about 4.5 s), and the context, which grows by each instance's state (4640
   bytes for 3.7's body).
4. Instance order is carried by wiring, not by a counter: it holds only while the flattener keeps connection order
   (p278g) and the control schedule is depth-first. CL1's rows p278d and p278g are the guard.
5. `$0` values differ from Pd's (3.3): only observable by printing `$0`.
6. A fractional instance number is dropped by `route` where Pd truncates (p278r): the ELSE routers send whole numbers
   (`else/loop`); unmeasured for others.
7. `-s S` with `S` below 0 or the instance number out of the float's exact integers: `route` compares floats exactly; Pd
   truncates the difference to an int (`:80`). Refused outside 0..2^24 (CL1).
8. The census is of names, not of boxes (it holds no `clone` text); 1.2 was read from the host's `pd-else` at the census
   commit, outside the container, and the sub-patches' messages are unread. The CL3 rows should be taken from the real
   abstractions' shapes, which can only be read outside the container too.
9. `clone` alone unblocks none of ELSE's 18 abstractions (1.2); the plan's value is vanilla compliance.

## 6. CL1 as a task text

CL1 lowers vanilla `clone` for control-only abstractions in `libpd` and `pdlang` mode: its content, files, rows and
Definition of Done are the CL1 row of section 4, its design section 3.
