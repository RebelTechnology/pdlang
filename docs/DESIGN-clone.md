# `clone` in the pd modes

Design only: nothing here is built, no row of `docs/STATUS.md`, `docs/OBJECTS.md`, `docs/FORMS.md` or
`harness/forms/*` moves. `clone` is refused in every mode today (`docs/FORMS.md` row `clone`;
`harness/forms/vanilla-0.56-5.tsv`, the `clone` row; its compliance-suite rows `pvan_clone*` in
`tests/cases/vanilla.mk` are `refused` in every mode). The refusal text is `crates/pdlang-control/src/control/classes.rs` `B50_NOT_LOWERED`
("class `clone` is not lowered by pdlang; hvcc rejects it too ..."). hvcc has no `clone` either, so hvcc mode keeps that refusal (C3, C5).

The goal is G6 (every patch vanilla Pd accepts, matching libpd) for the vanilla object `clone`
(`docs/VANILLA-SCOPE.md`, the operator's ranked item "then `clone`"). Every mode stays static (K8,
`docs/DESIGN-symbols.md` Q4): the instance count is fixed when the patch is loaded.

## 0. Basis

- Pd 0.56-5's `src/g_clone.c` at f009fd8d (810 lines; `sh harness/pd_src.sh` prints the tree). Cited as `g_clone.c:N`.
- 18 probe rows `p278a`..`p278r` in `5d0d5ee1:harness/testdata/clone-cycle275/probes/` (a `.spec`, the `.pd` that
  `python3 harness/mkprobe.py` wrote from it, the abstraction beside it, `<row>.events.txt`; `sh .../probes/gen.sh`
  regenerates all of them). Each ran in libpd (Pd 0.56.5) with
  `ci/container.sh run python3 harness/plibpd.py --mode libpd --bin $SCRATCH_DIR/pdlang_cargo_target/debug/pdlang
  --rows <rows file> --work $SCRATCH_DIR/work`; every row with a `clone` box has the verdict `refused` on the pdlang
  side (`clone` is not lowered), the Pd side rendered, and `work/libpd/<row>/pd.trace.txt` (the print and `error:`
  lines) and `pd.f32` (the audio) are what the tables below quote. A line `@T text` is the host time in ms (one
  512-frame block is 10.667 ms; `go1` fires in block 0, `go2` in block 1, ...); `error:` lines are Pd's console posts,
  which enter the trace. The probes are not in `ci/run.sh`.
- The usage of `clone` in the libraries. The census in the repo (`git show
  35ea9b65:harness/evidence/libinv-2026-11-12/abstractions.tsv`) holds only which abstractions use `clone` and what
  else each one needs (18 ELSE abstractions, 18 boxes: the `clone` row of `used-objects.tsv`); it holds no box text.
  The ELSE sources are not in the container's mounts, but a checkout of ELSE at the census's commit (ea4610c) on the
  host was readable outside the container, so the table in 1.2 comes from a read-only parse of those `.pd` files (a
  script that lists each `clone` box, the boxes wired to its inlets and the boxes it feeds; not kept in the tree).
  What neither the census nor the files show (the contents of sub-patches that feed a clone) is marked unknown (C6).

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
  census: "none lowered except `tanh~`"), so `clone` alone unblocks none of the 18 end to end: the value is G6, the
  vanilla object, not ELSE.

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
| `next`, `this`, `set` (the round-robin phase) | CL2 |
| `vis` (a no-op: libpd has no GUI, p278m prints nothing) | CL1 (dropped) |
| signal inlets and outlets of the abstraction (`inlet~` fans out to every instance, `outlet~` is their sum) | CL4 |

Refused by name, with the reason:

| Form | Reason |
|---|---|
| `-d`, `-di`, `-do` | multichannel signals are out of the ABI (`docs/VANILLA-SCOPE.md` line 39: the ABI has fixed mono signal connections); 12 of the 18 ELSE users use them (1.2) |
| a message `resize ...` sent to the clone | a run-time count (K8); 14 of 18 ELSE users send one; refused where a message box wired to the clone starts with `resize` (a `resize` built at run time cannot be seen and is dropped like any message the router rejects: section 5) |
| a message `fwd ...` | re-dispatch of an arbitrary message through the proxy (`:143-147`); no recorded use |
| `N < 1`, `N` or `S` not a literal integer, a non-integer `-s` | Pd's behaviour for `N < 1` (one instance and an error) is not measured; a computed count is a run-time count |
| the abstraction is not found, or is a built-in class, or has no inlet | Pd's text for the first two is `:191` / `:197`; the third gets a fake inlet in Pd (`:683`), unmeasured |
| the inner abstraction is recursive | the existing `abstraction-recursion` refusal of `Expander::expand` |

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

Fan-out order at the clone's outlet is the order of the parent's connections from the box (p278g `OUT0` before
`OUTB`): flattening a sub-canvas's `outlet` keeps the order of the parent's connects.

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
- DSP (CL4): Pd adds the instances' output signals in the order j = 0..n-1 (`dsp_add_plus`, `g_clone.c:595`) and runs
  instance `j`'s DSP chain from `canvas_dodsp` in that order (`:562`). The expansion connects instance 0's `outlet~` to
  the clone's `outlet~` first; the fan-in sum of the control's signal graph must add in connection order (to be measured in
  CL4: a sum of floats is not associative; the cluster bar is 90 dB, p278j's inputs are exact).

### 3.5 The signal case

`inlet~` of the clone is wired to inlet `k` of every instance (no routing: a signal inlet takes no message,
`g_clone.c:558`: `tempio[i] = sp[i]`, p278j); `outlet~` is the fan-in of the instances' `outlet~` (p278j: 3.0 =
1 + 2). pdlang refuses a control message through a sub-patch's `inlet~` / `outlet~` (the census row of bpbank~ in
`abstractions.tsv` ends with that refusal, truncated there); the router above never feeds a signal port. The abstraction's inlet kinds come from its
`inlet` / `inlet~` objects: `canvas_lets` counts both together, so CL1 adds a function that reports the kind per port
(refusing a signal port until CL4).

## 4. (d) Build plan

Each step is one Worker task of about 100-150 tool calls. Probe rows come from `p278*` (copy what a step needs into the
step's own `harness/testdata/<topic>/`; the `p278` rows stay as the measurement). A step's trace gate is
`harness/plibpd.py` in both pd modes with the Pd and pdlang print traces line-exact except Pd's `error:` lines (dropped by
the by-value compare; the deviation is registered in `docs/DESIGN-compat.md`). Every step: `cargo fmt`, clippy, `bash
ci/gate.sh quick`, and for a step that changes `crates/**` the hvcc irdiff is skipped only if hvcc mode's IR cannot move:
every change is behind `builtin_first`, so the step states `differing-outside-new=0` for its own rows.

| Step | Content | Owned files | Probe rows | Definition of Done |
|---|---|---|---|---|
| CL0 (done) | prerequisite (3.1): lower `list prepend <n>` (creation arguments after the sub-selector, as Pd's `list_prepend_new` does) in `libpd` / `pdlang` mode on the static path and on the run-time queue, host-fed; then measure that a host-fed `[route all]`, `[t a a a]` and `[route 0 1 2]` lower (p278q's router) | `crates/pdlang-control/src/control/expand.rs` and the queue / static lowering files the step names after `ci/where.sh list`, tests, the p279 rows (`tests/cases/vanobj.mk`, `tests/patches/vanobj`), `docs/STATUS.md` / `docs/OBJECTS.md` / `docs/FORMS.md` / `harness/forms/*` rows of `list prepend` | `list prepend 1`, `list prepend 0 1` and a host-fed one with a list, a float, a bang, a symbol and a selector message, each compared with libpd (line-exact, inf dB); p278q with its abstraction runs on the pdlang side; hvcc mode keeps its refusal text (`differing-outside-new=0`); the rows of the three status files move together. Measured: 15 p279 rows (now `tests/cases/vanobj.mk`), each inf dB and line-exact vs libpd in both pd modes (563 of 563 vanilla-object rows, 548 before), p279h = p278q's router with its abstraction; no shape refused; a run-time right inlet is refused by name (`docs/DESIGN-control-runtime.md` section 85) |
| CL1 | control-only core (after CL0): the flags `-s`, `-x`, both argument orders, leading-number routing, `all`, the outlet proxy, `vis` dropped; the refusals of section 2 with their texts; the kind-per-port helper | `crates/pdlang-front/src/pdtree.rs` (the branch and the `instance` split), a new `crates/pdlang-front/src/pdtree/clone.rs` for the parsing and the router text if the file grows, their unit tests, `harness/testdata/clone-cl1/` | p278a, b (its non-error lines), c, d, f, g, h, i, n, o, p, q, r | each row compiles in `libpd` and `pdlang` mode and its trace equals libpd's (rows with an `error:` line: only those lines differ, listed); a refused form gives its text; hvcc mode still refuses `clone` with today's text; the `clone` rows of `docs/STATUS.md`, `docs/OBJECTS.md` and `harness/forms/vanilla-0.56-5.tsv` move together |
| CL2 | `next`, `this`, `set`: the phase as a `[f]` / `[+ 1]` / `[mod n]` cell, `this` and `next` feeding the leading-number router; `all` keeps the phase (`:122-129`); `fwd` stays refused | `pdtree/clone.rs`, tests, `harness/testdata/clone-cl2/` | p278e | the p278e trace line-exact; `set` out of range is phase 0; a `next` after an `all` continues from the old phase (a new row) |
| CL3 | scale and state: `n` 50 and 256 with a real abstraction body (freeze~'s and the grain ones' shape), per-instance `\$0-name` send / receive and tables, a clone inside a clone, a patch holding `#A set <i>` records of a saved clone | `pdtree/clone.rs`, tests, `harness/testdata/clone-cl3/`, `docs/DESIGN-clone.md` section 5 numbers | new rows | compile time and context size at 256 instances measured and reported (the cap, if any, is decided here and written in `docs/DESIGN-compat.md` "Static capacities"); `$0-` names are distinct per instance; a saved clone's `#A` lines load |
| CL4 | signal abstractions: the inlet fan-out and outlet sum, `-s`, DSP order | `pdtree/clone.rs` (signal ports), the lowering only if the fan-in sum order needs it (`crates/pdlang-codegen/src/lower/**`, named by the step after measuring), tests, `harness/testdata/clone-cl4/` | p278j, plus a two-`inlet~` abstraction and one with a control and a signal inlet | the audio of every row >= 90 dB against libpd in both modes (p278j is exact: 3.0); a refused `-d`/`-di`/`-do` gives its text |
| CL5 | not a build step: the operator's decision on a run-time `resize` (14 of 18 ELSE users) and on multichannel (12 of 18): both need a design the static ABI does not have (a declared capacity with a run-time active count; multichannel signals). Written as an escalation by the Planner when CL1-CL4 are done | - | - | - |

## 5. (e) Risks and refusal texts

Refusal texts (new, pd modes only; the first line of each is the clang-style diagnostic the driver renders, naming the
box as the existing refusals do):

- `clone: the flag `-d` (multichannel signals) is not lowered by pdlang` (also `-di`, `-do`)
- `clone: a message `resize` to a clone is not lowered by pdlang: the number of instances is fixed when the patch is loaded`
- `clone: a message `fwd` to a clone is not lowered by pdlang`
- `clone: the number of instances must be an integer of 1 or more, written in the patch`
- `clone: abstraction `NAME` was not found` / `... is not an abstraction` (Pd: `clone: can't create subpatch` /
  `can't clone '%s' because it's not an abstraction`, `g_clone.c:191,197`)
- `clone: abstraction `NAME` has no inlet: not lowered by pdlang` (the fake inlet of `:683` is unmeasured)
- while CL4 is not built: `clone: the abstraction has a signal inlet or outlet: not lowered by pdlang`

hvcc mode and the unchanged B50 text stay as they are.

Risks:

1. Silent drops. A message the router rejects (a number out of range, a selector other than `all`, a `resize` built at
   run time) is dropped; Pd posts an `error:` line and also drops it (p278b) except `resize`, `next`... which Pd acts on.
   A patch that depends on `resize` built at run time (14 of the 18 ELSE users) would run with a wrong count and not be
   refused. Mitigation in CL1: also refuse a `clone` whose inlet is fed by anything that can build a selector, i.e.
   anything except a message box, a `[r]` of a patch name nothing else sends to, or another object's number outlet --
   decided at CL1 with the lowering's existing "what can reach this inlet" analysis, or accepted and listed.
2. The out-proxy for a symbol or a selector (p278p): `list prepend` may make `[n symbol hi]` where Pd makes `[n hi]`. CL1
   measures it in both pd modes before it claims the row.
3. Size. `n x (the abstraction's boxes)` plus 2n router objects per inlet: 256 x ~40 boxes is ~10k boxes for grain.live~.
   `docs/DESIGN-compat.md` "Static capacities" and the compile time are the CL3 measurement; nothing is known yet.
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
9. `clone` alone unblocks none of ELSE's 18 abstractions (1.2); the plan's value is vanilla compliance (G6).

## 6. CL1 as a task text

CL1 (DEL5 "vanilla objects in the pd modes", G6 "vanilla Pd compliance"; the design is `docs/DESIGN-clone.md`, section 3
and the CL1 row of section 4): lower vanilla `clone` for CONTROL-only abstractions in `libpd` and `pdlang` mode.

Prerequisite: CL0 (section 4) is merged: `list prepend <n>` lowers in both pd modes, host-fed. If it is not, this task cannot
run its rows on the pdlang side: stop and report that.

Facts to check first (each is a claim of the design: put what you find in `Process notes:` when one is wrong):
`Expander::expand` / `Expander::instance` / `Expander::find` / `load_with` in `crates/pdlang-front/src/pdtree.rs`; `clone` is
refused today with `B50_NOT_LOWERED` (`crates/pdlang-control/src/control/classes.rs`); the probes
`5d0d5ee1:harness/testdata/clone-cycle275/probes/p278*` hold the Pd traces' rows (rerun them with the command of the design's
section 0 for the exact lines).

Do:
1. In `Expander::expand`, when `builtin_first` and the class is `clone`, parse `[-s S] [-x] NAME N [args]` and `[-s S] [-x] N
   NAME [args]` as `g_clone.c:630-662` does, and write ONE sub-canvas (`#N canvas ... #X restore x y pd`) holding: the
   `inlet` objects; `N` instances written by the body of `Expander::instance` (split it so the body takes the file and the
   `$1..` list: `[S+j] ++ args`, or `args` with `-x`); per inlet `[route all]` -> `[t a a ... a]` (instance 0 on the
   rightmost outlet) -> inlet k of each instance, and its reject -> `[route S ... S+N-1]` -> inlet k of instance j (reject
   unconnected); per outlet `[list prepend S+j]` of each instance -> one `outlet` object. Design 3.2 has the details.
2. Refuse with the texts of design section 5: `-d`/`-di`/`-do`, `N` or `S` not a literal integer (`N < 1`), the abstraction not
   found / not an abstraction / without an inlet, a signal inlet or outlet in the abstraction (a helper that reports the kind
   of each port; `canvas_lets` counts only), and a message box wired to the clone that starts with `resize` or `fwd`.
   `vis ...` is accepted and dropped. hvcc mode: no change (its refusal text stays).
3. Measure and report (design risk 2): what `[list prepend n]` emits for a symbol and for a selector message in each pd
   mode against p278p; match Pd or refuse an abstraction whose outlet can send them, and say which.
4. Probes in `harness/testdata/clone-cl1/` (from `p278a`, `p278b` without its error-only go1-go4, `p278c`, `p278d`, `p278f`,
   `p278g`, `p278h`, `p278i`, `p278n`, `p278o`, `p278p`, `p278q`, `p278r`: written with `harness/mkprobe.py`, each with its
   `.events.txt`), and a gate leg or test that runs them in `libpd` and `pdlang` mode against libpd, traces line-exact except
   Pd's `error:` lines. Register the dropped `error:` lines and the fractional-number deviation (p278r) in
   `docs/DESIGN-compat.md`.
5. Move the `clone` rows: `docs/STATUS.md` (a row fits 160 characters), `python3 harness/gen_objects.py > docs/OBJECTS.md`,
   `harness/forms/vanilla-0.56-5.tsv` (`python3 harness/forms/vanilla.py --build`, `docs/FORMS.md`).

Owned files: `crates/pdlang-front/src/pdtree.rs`, `crates/pdlang-front/src/pdtree/clone.rs` (new, if the code outgrows
`pdtree.rs`), the unit-test module it declares from a file it owns, `harness/testdata/clone-cl1/` (new), `docs/STATUS.md`,
`docs/OBJECTS.md`, `docs/FORMS.md`, `harness/forms/vanilla-0.56-5.tsv`, `docs/DESIGN-compat.md`, `docs/DESIGN-clone.md` (the CL1
result and the corrected claims).

Definition of Done:
- Every p278 row of step 4 renders in `libpd` and in `pdlang` mode and its print trace equals libpd's, except the listed
  `error:` lines; a refused form prints its text; hvcc mode's output for every existing row is unchanged (`differing-outside-new=0`).
- A `clone` with `N = 256` of a 40-box abstraction compiles; the time and the number of nodes are in the report.
- `cargo fmt`, clippy and `bash ci/gate.sh quick` pass; the rows of the three status files agree (`full` checks it).
