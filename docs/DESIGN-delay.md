# DESIGN — delay lines (`delwrite~` / `delread~`)

Status: the design and its proven model (sections 1-6), and the lowering as built (sections 8-14). Model:
`harness/delay_model.py` (deleted with the `ci/run.sh model` tier; readable as `git show 3539ec72:harness/delay_model.py`).
All hvcc paths below are under
`../owl-hvcc-migration/upstream/hvcc/hvcc/`; `gen:` = the seed-pinned generated `Heavy_heavy.cpp` of the verbatim
`tests/pd/signal/test-delwrite.pd` (`harness.hvcc_generate_c(pd, dir, 1)`, sha256 prefix `a16d9930e0914aeb`).
Scope: the HV_SIMD_NONE build (HV_N_SIMD = 1, `generators/ir2c/static/HvUtils.h:109`), which is what both oracles
(`harness.py`, `emcc_oracle.py`: `-DHV_SIMD_NONE`) and OWL (`OwlProgram/compile.mk:51`) use.

## 1. What hvcc computes (semantics, with references)

Objects (`interpreters/pd2hv/libs/pd/delwrite~.pd`, `delread~.pd`): `delwrite~ T ms` = a table `del-T`, a
`__tabwrite~f`, two `__delay`s and a loadbang chain; `delread~ T ms` = `__tabhead`, `system`, two `__delay`s and a
`__tabread~f` on the same table. Everything control-side runs ONCE at init (loadbang, ts 0):

| step (gen: `cReceive_URfZDuXA_sendMessage`, l.412) | effect | refs |
|---|---|---|
| table created with length 256 | `size = roundup(len, HV_N_SIMD)`, `allocated = size + HV_N_SIMD` (mirror), zeroed, `head = 0` | gen:93; `static/HvTable.c:20-30` |
| delwrite~: `samplerate / 1000 * ms` → `resize $1` | float32 chain; `resize` takes `(int) ceilf(x)`, rounds up to HV_N_SIMD; equal size = no-op | `delwrite~.pd:7-15`; `HvTable.c:60-64,99` |
| table outlet (new size) → `t b a a` | mirror-delay := HV_N_SIMD samples; wrap-delay := `size` samples; bang → wrap-delay armed at ts 0+size | gen:252 `hTable_..._sendMessage`; `HvControlDelay.c:53,77` |
| delread~: `@HV_N_SIMD` → `max` right | minimum delay = HV_N_SIMD samples | `delread~.pd:46-48` ("add minimum delay of HV_N_SIMD"); gen:382 |
| delread~: `table del-T size` → `-` right, read-wrap-delay := `size` | | gen:358 `cSystem_B7CFnwzr`; `static/HvControlSystem.c:38` |
| delread~: `samplerate / 1000 * ms` → `max HV_N_SIMD` = **D** (float32) | | `delread~.pd:6-9,48` |
| delread~: `__tabhead` bang → `head − D` (head = 0 at init) → clear both read delays; `__tabread~f` float `−D` | `h = (u32)|−D|` (trunc), negative ⇒ `head = size − h`, aligned to HV_N_SIMD; outlet 1 `head` → `(head − size)·−1` = h → first-read-delay := h samples, armed at ts 0+h | gen:352 `cBinop_ZoxcrQT7`; `static/HvSignalTabread.c:40-52`; `HvControlTabhead.c:31` |

Timers (all `__delay`, `HvControlDelay.c`; fire = deliver at `ts + delay`, l.53):
- **write-wrap** (gen:217 `cDelay_FyKUpiC8`), period `size`: re-arms itself, arms **mirror** (+HV_N_SIMD) and bangs
  `__tabwrite~f` inlet 1 → `head = 0` (`static/HvSignalTabwrite.c:31`). Fires at t = k·size, k ≥ 1.
- **mirror** (gen:224 `cDelay_8J72dVSc`): `memcpy(buf+size, buf, HV_N_SIMD)` (`HvTable.c:107-108`). Fires at k·size+1.
- **first-read** (gen:319 `cDelay_xgi6XAUW`, created with the ms arg but its delay is overwritten at init): fires
  once at t = h, bangs `__tabread~f` (`head = 0`, `HvSignalTabread.c:36`) and arms **read-wrap**.
- **read-wrap** (gen:325 `cDelay_uMWlgASi`), period `size`: `head = 0`, re-arms. Fires at h + k·size.

Message timing: inside `process()`, before EACH HV_N_SIMD-sample step, every message with `ts < t + HV_N_SIMD` is
delivered (`templates/Heavy_NAME.cpp:215-216`, gen:464, `static/HvMessageQueue.h:69`). So a timer takes effect
**before the signal of absolute sample `ts`**, independent of the host block size — hvcc does NOT quantise messages
to block boundaries. Per sample the signal order is `__tabwrite~f` then `__tabread~f` (gen:484-485): write
`buf[w] = x; w += 1` (`HvSignalTabwrite.h:49-53`), read `y = buf[r]; r += 1` (`HvSignalTabread.h:98-100`).

**Closed form (measured, §3):** with `size = ceil(f32(f32(f32(sr)/1000)·ms_w))` and
`D = max(f32(f32(f32(sr)/1000)·ms_r), 1)`, `k = trunc(D) mod size`: `y[t] = x[t−k]` for `t ≥ k`, else 0.
Quirk (measured): when `trunc(D) == size` (sr·ms/1000 an exact integer and both ms equal, e.g. 10 ms @ 48 kHz, or a
sub-sample delay that `max` lifts to 1 with a 1-sample table) hvcc's delay is **0 samples**, not D. The mirror
region is never read in this configuration (read head wraps exactly at `size`), so it is not observable here.

**sr / bs dependence:** table size and every timer period depend on sr only (through the float32 chain above); the
host block size has no effect (proven at bs 1/16/32/64/480). HV_N_SIMD would matter (size rounding, aligned head,
4/8-lane noise~ init) — SIMD builds are NOT modelled (unknown, not needed: OWL + both oracles are SIMD_NONE).

## 2. Static schedule, not runtime timers (evidence)

Every timer is armed at init from `size` and `h`, both pure functions of `(sr, ms_w, ms_r)`; no signal value ever
reaches the control graph, and the patch has no `delay-ms` inlet input. The timer schedule is therefore a static
periodic schedule computable at init: w resets every `size`, r resets at `h + k·size`. Measured: the closed form
(no events at all) equals the event-driven model with **0 differing samples on all 13 rows** (§3), and both equal
hvcc. Not covered (unknown) by that measurement: a message into `delread~`'s `delay-ms` inlet (re-runs the head/first-read
chain at runtime; lowered on the run-time queue, "hvcc mode" in the run-time delay section below), `delread~` longer than its `delwrite~` (`h > size` → `size − h` wraps u32,
`hv_assert` would abort; not run), several readers per table, and `delread~` placed BEFORE `delwrite~` in signal
order (feedback). The last one matters: by reading the code (NOT run), read-before-write would make the
`trunc(D)==size` case read the previous lap (delay `size`, not 0); pdlang must take hvcc's signal order from the
graph, not assume write-first.

## 3. Proof (model vs hvcc), all in `pdlang-ci:c30`

`bash ci/container.sh run python3 harness/delay_model.py --emcc` (in a worktree of 3539ec72) → verbatim patch, differing float32 samples:

| geometry (sr/bs/blocks) | table size | D | delay | vs native hvcc | vs emcc hvcc |
|---|---|---|---|---|---|
| 48000 / 480 / 100 (harness) | 2815 | 2814.888 | 2814 | **0** / 96000 | **0** |
| 48000 / 64 / 750 | 2815 | 2814.888 | 2814 | **0** / 96000 | **0** |
| 44100 / 1 / 44100 | 2587 | 2586.178 | 2586 | **0** / 88200 | **0** |

`run_probes.py` adds 96000/32, 22050/480 on the verbatim patch and 4 fresh probes (integer 10 ms → delay 0;
0.01 ms → size 1, delay 0; 100.3 ms; write 100 ms / read 30 ms): **13/13 rows 0 differing vs native AND vs emcc**,
closed form == model 13/13, emcc == native 13/13. Discrimination: delay ±1 sample → 8820..180744 differing samples
on every row (the compare is sensitive). Constants used are hvcc's library literals (`noise~.pd:3,6,18`,
`HvControlRandom.c:32-33`); the only value read from generated C is the `cRandom_init` seed (as pdlang's
`--noise-seed` already does).

## 4. Minimal pdlang machinery (no scheduler)

Per `delwrite~ T` (one table, shared by all its readers): ctx state = `u32 size`, `u32 w`, `float buf[capacity]`.
Per `delread~ T ms`: `u32 r`, `u32 k`-or-`h` (init-time). `pdlang_init(ctx, sr)` computes `size` and `h` with the
EXACT float32 chain of §1 (f32 divide, f32 multiply, `ceilf`, `fmaxf`, trunc) — these are k-rate constants like
osc~'s increment — zeroes `buf[0..size)`, sets `w = 0`, `r = size − h` (aligned, HV_N_SIMD = 1).
Per sample, in hvcc's signal order: writer `buf[w] = x; w = (w + 1 == size) ? 0 : w + 1`; reader
`y = buf[r]; r = (r + 1 == size) ? 0 : r + 1`. This reproduces every reset of §1 (w resets at k·size, r reaches
`size` exactly at t = h + k·size). Mirror slot not needed for fixed-delay reads. Render and ctx paths identical;
no float op beyond the init chain, so 0 fast-math and fma count trivially == hvcc (none).

## 5. Ctx ABI: sr-dependent buffer, additively

Today `pdlang_ctx_size(void)` has no `sr` (`docs/STATE-ABI.md:13`). Buffer bytes = `4·(size + HV_N_SIMD)` with
`size ∝ sr` (this patch: 11 264 B @ 48 kHz, 10 352 B @ 44.1 kHz, 22 524 B @ 96 kHz, 5 180 B @ 22.05 kHz).
- **Option A (recommended):** compile-time capacity for a declared max sr. New flag `-fmax-sample-rate=<hz>`
  (clang-style; default 48000 for thumbv7em/OWL — OWL runs at 48 kHz — and 96000 for native/wasm).
  `pdlang_ctx_size()` keeps its signature and returns the size at max-sr (capacity is monotone in sr, so any
  `sr ≤ max` fits). `pdlang_init` stores the real `size`. Additive: no existing symbol changes; patches without
  delays are byte-identical (no new slots). Add `int32_t pdlang_ctx_max_sr(void)` so hosts can check.
  OWL @ 48 kHz cost for this patch: 11 264 B + 12 B heads (OWL's actual RAM budget: unknown, not checked).
- **Option B:** additive `int32_t pdlang_ctx_size_for_sr(double sr)`; `pdlang_ctx_size()` = size for the default
  max-sr (as A). Exact memory for any sr, but a host using the old call with a larger sr overflows silently —
  needs an init-time capacity check (`pdlang_init` would need the byte count: another additive entry point).
  Recommend A now, B later if a host needs > max-sr without recompiling.
- `pdlang_render(out, sr, bs, nblk)` (render path) allocates the same buffer on its own stack/static: capacity at
  max-sr too (prefer a static/ctx buffer over an alloca of ~11 KB on Cortex-M).

## 6. `vd~` / `delread4~` delta (from `libs/pd/vd~.pd`, not modelled)

`vd~` is signal-rate, no timers: `__tabhead~f` (write head as a signal, l.53) − `delay·sr/1000` (`*~`, l.4-5,49),
wrap into the table with `__lt~f`/`__and~f`/`+~` (l.23-30), `__cast~fi` (l.34), two `__tabread~if` at i and i+1
(l.58, 63) and `-~ *~ +~` interpolation (l.14-17). New for pdlang: a per-sample head signal, random-access reads,
int casts, and the **mirror** slot (the i+1 read at `size` hits `buf[size]`, which is why hvcc mirrors). Exact
min/max clamps, the HV_N_SIMD minimum and interpolation formula are unknown until its C is read like §1.

## 7. Proposed task

The task that built the hvcc-mode delay lines of sections 1-5.

## 8. Cascaded lines at the root, and `s~` / `r~` / `throw~` / `catch~` beside delay lines

Own rows: no rows file (the sweep of these shapes measured 28 rows,
all inf native + wasm). Tests: `lower/delsr_tests.rs`.

**Cascaded lines.** The fallback in `DelayPlan::build` (a cascade or cross-coupling the rules of sections 1-5 refuse
is ordered by `hv_delay_seq`, hvcc's per-graph order) is not gated on a fan-in `delwrite~`; `tests::delay_hard_errors`
and `tests::vd_hard_errors` assert the lowered shapes. The input chains that order a read before the write it feeds
hold every edge in hvcc mode and only Pd's DSP connections in libpd / pdlang mode (section 12, "Delay lines joined
through a control path").

**What decides the order of a var against a delay line.** In one graph's dict hvcc has (VS06 VS07 VS18-VS20): every KEPT object in
object order (the `delwrite~` / `delread~` / `vd~` graph instances among them), then the `__var~f` / `__varwrite~f` / `__varread~f`
objects `remap_send_receive` appended (names in registration order, VS04), then the objects reduce re-adds (`dac~`, the HLang binops,
VS16 VS17). `order_signal_objects` walks the LEAVES in dict order, each with its parents depth-first (VS08 VS09); a `delwrite~` and a
`__varwrite~f` are leaves (no outlet, VS10), a `__varread~f` is a root and is placed alone at the first leaf that reaches it.

* A `delwrite~` leaf is a kept leaf and runs before every `__varwrite~f`. A `r~` whose value a delay-line writer's input chain reaches
  is therefore read BEFORE the var is written (`ReadKind::Delayed`: the previous sample); one reached only by a var write or a `dac~`
  after the write is `Alias` (the current sample). The object order of the `s~` and the `delwrite~` does not matter (rows ds01 ds02).
* A delay READ whose only leaf is a var write or a `dac~` runs after the `delwrite~` of its table, which is what `DelayPlan` already
  gives a reader outside its own writer's input chain. So the var leaves never change a delay read's order, and a `delread~` / `vd~`
  inside an `s~`'s input chain needs no new delay model (rows ds05 ds07 ds15 ds16 = Cloud_Delay's and PD_Phaser's shapes).
* In hvcc mode `HvGraphs::before` has the same three leaf classes in every graph: a connected `s~` / `send~` / `throw~`
  is a var leaf, after the graph's kept leaves and before its replaced ones, the var leaves of one graph in
  `remap_send_receive`'s order (`hv_remap_order`: names by their first object in file order, a sub-patch's boxes at
  the place of its `#N canvas` line). So an `s~` that ends a delay-line read's path inside a sub-patch places that
  read after the graph's `delwrite~` leaves (row `hvbus-bell`), as at the root. The pd modes keep the two classes.
* `HvGraphs::var_reach(r, sends)` classifies the leaves that reach a `r~` / `catch~` as kept / var / replaced; `SendRecvPlan` turns
  that into Alias / Delayed / the two-send sum / the `catch~` mix. An unmodelled leaf class is that read's own error. Without delay
  lines the historical rule (var writes only) is untouched.
* `build_module` resolves the var inputs and the delay writers' inputs in a loop until neither grows (an `r~` inside a writer's chain
  interns a var of its own, pre-seeded at the sample start).

**Cascade + root `s~` / `r~`.** `DelayPlan::build_in(.., force_hv)` accepts root-level `s~` / `r~` / `throw~` / `catch~` when no delay
line is inside a sub-patch (rows ds13 ds19-ds22). **Refused, with their cause:** a delay-line object in the input chain of an `s~` in a
patch with cascaded lines (not proven: in the per-graph emission each read is evaluated at its place in the sequence and nothing
orders it against the `s~`'s input; no hvcc row was run for the lowered shape; corpus-errors `herr96_ds14_*`); a delay line inside a sub-patch with an `s~` / `r~` at the root
is compiled in hvcc mode (section 13; ds24 is a corpus row); the sub-patch rules lower rows ds12 ds23.

## 9. `delread~` under `-fcompat=libpd`

Under `-fcompat=libpd` (`patch.compat`, `docs/DESIGN-compat.md`) `delread~` follows Pd 0.56-5 (pure-data `f009fd8d`,
`src/d_delay.c`, `src/d_ugen.c`). hvcc mode is unaffected. Code: `crates/pdlang-codegen/src/lower/delay.rs` (`pd_*`,
`PdRead`, `DelayTable::pd`); the init IR is called from `build.rs`, and `PD_DELAY_LOWERED` (`delay.rs`, true) turns
the rule on in the pd modes.

**The rule.** With `n` = 64 (the root block):
- Line length `c_n = round_up4(max(1, (int)(ms * sr * 0.001f))) + n` (`sigdelwrite_update`, `d_delay.c:41-44`, float32).
- Rounded delay `R = (int)(0.5 + sr_ms * ms)` with `sr_ms = (float)(sr * 0.001)` (`d_delay.c:243-244, 276`): round half up.
- Pd reads `clamp(R + n - zerodel, n, c_n)` samples behind its write phase (`d_delay.c:245-247`). The output lag is
  `clamp(R, 0, c_n - 64)` when Pd's DSP chain runs the `delwrite~` first (`zerodel` 0), and `clamp(R, 64, c_n)` when it
  runs it after the reader (`zerodel` 64). So the full `delwrite~` length is reachable, a delay longer than the line
  clamps to it, and the minimum delay is 0 or 64.
- **Which runs first** (`pd_writer_first`): `canvas_dodsp` prepends every object with a `dsp` method to the sort list in
  creation order, so the list runs from the last created; `ugen_done_graph` visits each object with no connected signal
  inlet in list order and schedules depth-first every object whose signal inlets are all filled. An object therefore
  runs during the walk from its earliest-created signal source. `delread~` has no signal inlet, so it is a source. The
  writer runs first iff the lowest-index source among its signal ancestors was created after the reader. A reader that
  feeds its own writer is always after it. Control connections (from non-`~` objects and from `env~` / `snapshot~` /
  `threshold~`) do not count.

**Per-sample form.** The ring holds `c_n + 2` samples (`pd_size_ir`, capped at the compile-time max sr; section 14); a
reader's head starts at `size - D` (0 when `D` = 0, `pd_head_ir`). The round half up is exact in float32:
`trunc(y) + (y - trunc(y) >= 0.5)`. The block-wise Pd read equals the per-sample read for every `D`: a lag below 64 occurs only
when the writer runs first, and pdlang then reads after the write. A reader pdlang reads before its write (feedback) has `D >= 64`.

**Covered forms.** The creation-argument delay: any finite value, including 0, a negative value (clamps to the
minimum), a value longer than the line (clamps to the line), and a missing argument (0, Pd's `A_DEFFLOAT`). Both creation
orders, two or more readers, feedback, cascaded lines at the root.

**Cost.** 70 to 74 more floats per line than hvcc mode's (`pd_mode_extra_state_per_line`: the block, the round-up to 4,
the ring's 2 extra samples and the `vd~` guard's 5 words, section 14). The init computes `sr * 0.001` in double as Pd
does. On thumbv7em that is `__aeabi_f2d` / `__aeabi_dmul` / `__aeabi_d2f` at init only. Nothing changes per sample.

**Refused under `-fcompat=libpd`, with clang-style messages naming the shape:**
- any `delread~` in a patch with sub-patches or abstractions ("its minimum delay follows Pd's DSP sort order, which is
  modelled for a patch without sub-patches or abstractions only"). A sub-canvas sorts its own list when its `dsp` runs.
  That is not modelled.
- a signal connection from a `~` class pdlang does not know as signal-only, in the writer's input chain.
- a writer Pd runs first whose reader pdlang reads before the write (a guard: no known patch).

**Not covered:** `delwrite~` with 0 or no length (still refused). A line also read by `vd~` / `delread4~` is a pd-mode
line too, Pd's `sigvd_perform` over the guarded ring of section 14.
Delay-time messages into `delread~`: section 10.

**Measured**: inf dB against libpd on 16 probes × 2 rates (19 /
19.99 / 20 / 0 ms in both orders, j103e 10.011 ms, two readers, feedback, longer, negative). The missing-argument form is
unit-tested only: `pdref.py` needs an hvcc render, and hvcc refuses that patch. The corpus `delread~` rows
with `phasor~` sources score >= 107 dB, 12 of 15 at inf; the other 3 are limited by `lop~` / `bp~`.

## 10. A delay-time message into `delread~` (libpd / pdlang mode)

**Pd's rule** (`src/d_delay.c:236-249` `sigdelread_float`, `:251-270` the perform routine, `:272-296` `sigdelread_dsp`). A
float stores `x_deltime` and at once computes `delsamps = (int)(0.5 + sr_ms * ms) + n - zerodel`, clamped to `[n, c_n]`,
with the same `sr_ms`, `n` and `zerodel` as the creation delay (section 9); `sigdelread_dsp` recomputes it from `x_deltime`
when DSP starts. The perform routine reads `delsamps` once per block, `c_phase - delsamps` behind the write phase, so a
message (in Pd's scheduler, before the tick's DSP) takes effect for the whole next 64-sample tick. A list is its first
float (`m_obj.c` `obj_list`: `delread~` has no other inlet), `float f` / `list f` are the float, and a bang posts "no
method for 'bang'" and changes nothing. Measured against libpd (the p297 / p298 rows of
`tests/cases/vanobj.mk`, inf dB and line-exact in both pd modes): delay 0 with the
writer and with the reader sorted first, a negative delay, one past the line, the half-sample rounding (a counter walking
48 + k / 4 samples), a reader in an abstraction, two readers of one line, a 1 ms metro (the last float of a tick wins),
a 1000 ms line, an `env~` of the reader.

**What is built.** Every route takes the run-time queue: a pd-mode patch with a control edge into a `delread~`'s inlet 0
(`control/build_queue.rs` `q_delread_target`) goes to it like a message-driven `tabwrite~` (`plan.rs`, the loadbang
message, a host receive and a `metro` chain alike; an `env~` beside it is admitted). The queue gives the reader two cells,
the delay in ms and a pending flag (`QueuePlan::delr_cells`); a float stores both (`qsim.rs` `send_sig_delread`). In the
per-sample body, after the sample's due messages and before its delay-line reads and writes, a pending delay at a tick
start (`now mod 64 == 0`) re-seeks the reader (`delay.rs` `pd_delread_apply`): the head moves to `w + r0 mod size`, `w` the
line's write head and `r0` the init's offset for that delay (`pd_head_ms_ir`, the same rounding and clamp as `pd_head_ir`),
and the flag is cleared. The heads advance together, so at a sample start the reader lags the writer by the delay exactly
as the init head does. A flag set mid-tick (a pdlang-mode host message at its own sample) waits for the next tick start, as
Pd's perform does. The cost is a branch-free select chain per queue-driven reader per sample; a patch without one is
unchanged.

**hvcc mode.** Every route (a loadbang message, a host receive or parameter, a `metro` chain) takes the same two queue
cells, the ms cell starting at the creation argument; the reader re-seeks at the message's own sample from the table's
write head as hvcc's libs/pd/delread~.pd does (`hv_delread_apply`; docs/HVCC-SCOPE.md, "Delay time messages";
`tests/cases/hvdelt.mk`).

**What stays refused.** In the pd modes: a message box
wired to the reader whose constant message is no float (a symbol, `set ...`, a bang, which Pd answers with a console
error pdlang does not post) keeps the static schedule's signal-only text (`q_delread_target`); a symbol that reaches the
reader at run time (`PD_DELREAD_MSG_REFUSAL`; a host bang is a no-op, as in Pd but without its post); a line below one tick (a reader inside a `block~ 32`
canvas, or outside one whose line is written inside it: the canvas's own refusals, as for a creation delay), and a reader
of a name no `delwrite~` writes (this plan's "runtime delay-time messages" text; Pd outputs zeros and posts an error).
Not measured: a reader of a line a `vd~` also reads.

**The corpus patches** (`dev queue-diag --all`, pdlang mode, release build; no `delread~` row is left). sprayloops:

    coupling: a signal -> control edge: `env~` (node 88) outlet 0 -> `>` (node 99) inlet 0
    coupling: a signal -> control edge: `env~` (node 88) outlet 0 -> `mtof` (node 111) inlet 0
    refusal: control: `pipe` (node 94): the run-time control queue cannot prove a bound of at most 256 pending messages ...
    refusal: control: `pipe` (node 100): the run-time control queue cannot prove a bound of at most 256 pending messages ...
    queue: OK after the removals above

(the two `env~` rows are the static route's coupling check; the queue lowers `env~`). Its next blocker, the first error
of a compile in both pd modes, was `pipe` (node 94)'s pending-message bound (lifted: section 11). clickstrings1:

    coupling: a signal -> control edge: `env~` (node 86) outlet 0 -> `dbtorms` (node 81) inlet 0
    coupling: ... `metro` (node 111) outlet 0 -> `tabwrite~` (node 112) inlet 0
    coupling: ... `msg` (node 1048584) outlet 0 -> `tabwrite~` (node 1048585) inlet 0
    coupling: ... `msg` (node 2097179) outlet 0 -> `block~` (node 2097174) inlet 0
    coupling: a signal -> control edge: `bang~` (node 3145732) outlet 0 -> `f` (node 3145729) inlet 0
    refusal: control: `block~` (node 2097174): class `block~` is not lowered by pdlang ...
    refusal: control: `snapshot~` (node 10485766): a run-time-queue `snapshot~` in a patch that also has an `env~` ...
    refusal: control: `snapshot~` (node 10485773): a run-time-queue `snapshot~` in a patch that also has an `env~` ...
    refusal: control: `@hv __slice` (node 41943494): the run-time control queue dispatch program is too large ...
    stop: the refusal names no node to remove

Its next blocker is a check before any route: a `tabreceive~` (node 2097177) inside a signal sub-patch, whose place in
the parent's signal order is not modelled.

## 11. On the way to sprayloops: the capped pool, root `$0` delay-line names, order-free table readers (pd modes)

The FFT-corpus patch `sprayloops.pd` holds `metro`, so only the run-time queue can take it. Its refusals, found one after
another by replacing each refused box in a scratch copy, were: (1) its two `pipe`s (nodes 94, 100), fed by `env~` (node
88) through `> 75`, `change`, `moses 0.1`, `t b`, `random 3` and `route 0 1`, with no bound any timing rule proves;
(2) three `tabreceive~ $0-hann` in `pd ifft`, beside delay lines inside signal sub-patches; (3) its 16 root delay-line
names written with `$0`; (4) a `delread~` whose Pd order depends on the outlet order of 5 sub-patch boxes; (5) `pd ifft`
(a `block~ 512 4` region holding `rifft~` and `tabreceive~`) and `pd resonator1/pd delayline` (a `block~ 1` canvas holding
`vd~`, `lop~` and three control `inlet`s). Steps 1-3 are lifted in libpd / pdlang mode; hvcc mode keeps the refusals of
steps 2 and 3 and their texts, and has its own capped pool of hvcc's 8 slots for step 1 (below).

**1. The capped pool** (`delay-pool-cap`, docs/DESIGN-compat.md "Static capacities"). Pd's `pipe` keeps any number of
pending messages (`src/x_time.c` `pipe_list`: one hang per message). No compile-time bound exists for an `env~`-driven
feeder: `env~`'s period in ms shrinks as the sample rate grows, and no rule (I, T, T4) reads a signal-driven period. In the
pd modes a delay no rule bounds by the pool cap (`PD_DELAY_SLOTS_MAX` = 256 by default; `--max-pending-messages=<n>`,
1..4096, sets it per build, `control/pipebound.rs` `pd_delay_slots_max`) -- no bound, or one above it -- keeps a pool of
exactly the cap's slots, 256 by default (below 8 too: a count proven at most 8 is never capped)
(`control/build_queue.rs` `bq_delay_bounds`: the fixed point counts it as the cap by construction, `QDelay::capped` holds its
posted-flag cell and class). A schedule into a full pool is dropped and the box's first drop posts `error: pipe: pending
capacity 256 full: message dropped` (the cap in force; the compiled queue, `lower/queue_gen.rs` `QStmt::Sched`, and the reference run,
`control/queue.rs`, alike); a delivered message frees its slot. The compile prints one warning per capped box:

    pdlang: warning: control: `pipe` (node 94): no rule bounds its pending messages, so it keeps at most 256 (a schedule
    into a full pool is dropped and posts `pipe: pending capacity 256 full: message dropped` once)

A delay a rule bounds keeps its proven pool and no warning. The cap is the last resort (`build_queue`): the queue is
first built as before, with the receives that have an in-patch sender as host receivers and then without them;
only when both refuse is it built again, the same two ways, with the cap allowed. So no patch that
built before changes (FascinationMachine II keeps its plan without those host receivers rather than capping two
`pipe`s; unit test `a_plan_without_host_receivers_wins_over_a_capped_pool`). Still refused, with their texts: a flushed delay no rule
bounds (a flush dispatches every pending message, so a drop would change what it sends:
`QUEUE_PD_SLOTS_REFUSAL`, whose text names the cap in force, `the run-time control queue cannot prove a bound of at
most 256 pending messages on this delay (...)`), and a delay the counting walk
cannot follow.

hvcc mode has the same last resort with hvcc's own pool: a delay no rule bounds by 8 keeps exactly 8 slots, hvcc's
`__HV_DELAY_MAX_MESSAGES` (`QDelay::silent_cap`; `--max-pending-messages` is ignored). hvcc's `__delay` puts a message
into the first free of its 8 slots and schedules nothing when none is free (`HvControlDelay.c:54-61`), then
`hv_assert`s: built without asserts (NDEBUG) it drops the message silently, which is what pdlang lowers -- the generated
code's full-pool branch skips the schedule, with no post and no posted-flag cell, so traces stay comparable. The
harness's hvcc builds keep asserts, so a row whose events reach a 9th pending message has no hvcc output to match
(hvcc aborts, rc -6). The compile prints:

    pdlang: warning: control: `pipe` (node 2): no rule bounds its pending messages by 8, so it keeps at most 8 as hvcc's
    `__delay` does (a schedule into a full pool is dropped silently; hvcc built with asserts aborts there instead)

As in the pd modes, a patch that built without the cap keeps its pools and IR, and a flushed delay no rule bounds, or one
the walk cannot follow, keeps `QUEUE_SLOTS_REFUSAL` (`the run-time control queue cannot prove at most 8 pending messages
on this delay (hvcc's delay holds 8 pending messages; a 9th stops hvcc's run)`: hvcc's `__delay` has 8 slots, a 9th
trips `hv_assert`, HvControlDelay.c:61). The loadbang-only static
timed path (`control/timed.rs`) is apart: in hvcc mode it drops a 9th pending message on one delay, silently, with the
same warning (`TimedPlan::capped_warnings`), and in the pd modes it keeps every pending one
(docs/DESIGN-control-runtime.md section 13 "A full delay"). Measured: the
OWL library's Fascination_II and TralfamadorianDelay MATCH hvcc under the plib events (both gated,
`harness/plib/gate-patches.txt`); of the 11 hvcc-mode probes the 8-slot refusal pinned, 4 MATCH hvcc's trace and 7 abort
hvcc's render on their 9th message (`harness/corpus-errors.txt`, the `RETIRED` rows naming `hvcc-delay-cap`). Measured
in the pd modes: the p299 rows (an `env~`-fed pipe, its floats, a host
receive, a host-set delay, a provable pipe beside a capped one, two capped pipes behind one `env~`, sprayloops' own chain,
host `clear`s), each under the cap: inf dB and line-exact vs libpd in both pd modes.

**The pool as data (libpd / pdlang mode).** A delay's pool is code of a fixed size whatever its slot count
(`lower/queue_gen/pool.rs`; hvcc mode keeps its 8 unrolled slots, `HV_DELAY_SLOTS`). The queue block holds, per delay in
delay order, `QDelay::slots` slot words (`sl_word`: the node index of a pending message, -1 free) and a used-slot bitmap of
`slots / 32` words rounded up (`um_word`: bit `s % 32` of word `s / 32` set while slot `s` is used, the bits past the last
slot always set); and per node one word, the slot its node was scheduled into (`QLayout::ns`). Every operation is a loop
with a constant trip count, marked `llvm.loop.unroll.disable` (unrolled, LLVM's factor grows with the trip count: 16 at
4096 slots, +7.7 KB of `.text` on TralfamadorianDelay):

- a schedule takes the LOWEST free slot: the first bitmap word with a clear bit, its lowest clear bit (`cttz`), at most
  `slots / 32` word loads; a full pool (no clear bit) drops the schedule, and a capped box's first drop posts, as before;
- a dispatch frees its node's slot from the node's slot word, without a scan, when that slot still holds the node (a
  flush's final reset may have freed it and a later schedule reused it: then the node is in no slot, as the scan found);
- `clear` unlinks every used slot's node, slot by slot, then frees every slot; `flush` walks the slots in slot order,
  re-reading each slot word: a used slot is freed (word and bit) before its message runs, the message runs with the
  dispatch's time, its node is unlinked; then every slot is freed (a node a flushed body scheduled into a slot the walk
  had passed stays pending without a slot);
- init sets the slot words, the bitmaps and the nodes 1 .. n (whose count grows with the pools) in loops. A plan without
  a delay has no bitmap and no node slot words, and keeps its init.

So every message gets the slot the unrolled first-free search gave it, and `clear` and `flush` act in the same order, so
the renders and traces do not move. That order is Pd's wherever a plan admits a flush: Pd's `delay` holds one clock (a
new message reschedules it, `src/x_time.c:84-91`) and has no `flush`; a `pipe` prepends each message to its hang list
(`src/x_time.c:611-612`) and `pipe_flush` ticks the list's head until it is empty (`:618-621`, each `hang_tick` unlinking
its hang, `:529-543`), newest first, as `makenote_stop` does (`src/x_midi.c:910-921`). Slot order is oldest first
whenever no slot was reused, so the two agree only while at most one message is pending: a flushed pd-mode `pipe` or
`makenote` with a larger bound is newest-first (`QDelay::newest_first`, `control/build_queue.rs`). Its pool keeps a
schedule number per slot after the node slot words (a counter word, then the slots of each such delay; the counter is
written into the slot a schedule takes, then counts on, mod 2^32), and its flush, in rounds, frees and dispatches the
used slot of the least `counter - 1 - number` until none is used (no flushed body reaches its own delay, so at most
`slots` rounds); hvcc mode and every other delay keep the slot walk. A flushed delay keeps at most 8 slots, so a
flushed pd-mode `pipe` or `makenote` builds on the queue when a rule proves it holds at most 8: a timing rule on the
plan without its flushes (`flush_dropped`: a metro-fed one, `tests/cases/pflush.mk`), or the count of the messages ever
scheduled on it, when that is finite (`control/bounds.rs` `feed_total_bound`; `tests/cases/pfdel.mk`, a box fed from
loadbang-started `del`s, one re-armed once). That count takes target 0 (the loadbang body) as run once, a delay's
target once per message scheduled to it and a host, `env~` or GUI target as run any number of times; a feeder that
reaches itself (a self-rearming `del`, a `metro`) or a schedule in a loop or a procedure leaves it unbounded. A
message pending at any time was scheduled before it, and a flush or `stop` only sends pending messages early, so the
count bounds the box whatever the timing. A box fed both by such finitely-run bodies and by one periodic source (a
`metro`, a `del` that re-arms itself) takes the sum of two parts (`control/bounds.rs` `split_feed`;
`tests/cases/pfdel.mk` rows `pfm_*`): the messages the finitely-run bodies ever schedule on it, counted as above, and
the smallest bound a timing rule proves on the plan holding only the other feeders' schedules on it (every schedule
on it from a finitely-run body removed), read without its flushes as above. Each pending message was scheduled by one
kind of feeder, and the removed statements only add messages to the box, so the periodic feeder's schedules keep at
most the rule's bound pending in the plan too. A box with two periodic feeders (no timing rule bounds a delay fed by
two delays), or one whose sum, a total or a timing bound is above 8, is refused (`QUEUE_PD_SLOTS_REFUSAL`); hvcc mode
keeps its 8-slot proof. The pending-bound fixed point
counts its rounds only for the delays that are not capped (a capped delay's count is the cap by construction):
`(max(cap, 8) + 1)` rounds per such delay, plus 2. The counting walk gives up past `PEND_WALK_CAP_PD` (4096) pending
on one delay, or past 16 times the cap when that is larger (`pend_walk_cap_pd`: 65536 at a cap of 4096, where 4096
refuses TralfamadorianDelay at `metro` node 123).

Measured (TralfamadorianDelay `T4DLTD_v101.pd`, pdlang mode, `-c`, release builds of the base c5ef92f5 and of this pool
with only `PD_DELAY_SLOTS_MAX` edited; at 4096 both builds also need `PEND_WALK_CAP_PD` raised past the cap, 65536 here,
or the counting walk gives up and the patch is refused at `metro` node 123). Object bytes and compile seconds (wall clock
in the image, best of 3); native timing of the patch: a C host (`pdlang_process_in`, a 220 Hz input, the host
parameters at their defaults), 30 s at 48 kHz, ns per 64-frame block, best of 3:

| cap | native `.o` base / pool | compile s | thumbv7em `.o` base / pool | compile s | ns / block base / pool |
|---|---|---|---|---|---|
| 64 | 76280 / 50464 | 0.55 / 0.25 | 57728 / 37104 | 0.78 / 0.26 | 4178 / 4169 |
| 256 | 148632 / 51040 | 1.55 / 0.27 | 107000 / 36176 | 2.15 / 0.26 | 4182 / 4167 |
| 1024 | 512640 / 50656 | 6.08 / 0.30 | 394120 / 36804 | 9.28 / 0.30 | 4177 / 4167 |
| 4096 | 1843208 / 50912 | 52.97 / 0.47 | 1470672 / 36844 | 64.93 / 0.47 | 4174 / 4171 |

The native timing does not load the pool: at the default parameters, and at every setting of the four pots in {0, 0.5,
1} and the two buttons in {0, 1}, the pipe never fills in 30 s (no drop post), so its column is the patch's cost at a
light pool load, flat in both builds. Per schedule into a full pool the base runs `cap` load / compare / select steps (and
each dispatch `cap` more); the pool runs `cap / 32` word loads (2 at 64, 128 at 4096) and an O(1) dispatch.

The irdiffs (release, default rows, base c5ef92f5): hvcc `differing=0`; libpd and pdlang each `differing=3361` of 9094
comparisons, on 845 rows, every one a plan with a delay (`dev queue-diag`: `delays N`, N > 0). `harness/plibpd.py` on
those 845 rows with the base and the pool's binary: the same dB and trace columns on every row, in both pd modes.

Through the flag (`--max-pending-messages=<n>`, one release build of the flag's branch, the base 893e1ff8 for no flag;
the same patch, mode, targets and timing), object bytes
and compile seconds; the four capped boxes' warnings name the cap. No flag and `=64` (that build's default) are byte-identical to
the base's objects on both targets. Within noise of the constant-edit pool column above:

| `--max-pending-messages` | native `.o` | compile s | thumbv7em `.o` | compile s |
|---|---|---|---|---|
| (none, base) | 50464 | 0.26 | 37104 | 0.28 |
| 64 | 50464 | 0.26 | 37104 | 0.28 |
| 256 | 51040 | 0.28 | 36176 | 0.28 |
| 1024 | 50656 | 0.32 | 36804 | 0.32 |
| 4096 | 50912 | 0.49 | 36844 | 0.49 |

The default is 256 (an OWL Genius run of TralfamadorianDelay overflowed 64 after about 3 s and not 256 in
30 s; docs/DESIGN-compat.md `delay-pool-cap`). With it, no flag and `=256` are byte-identical (native `-c` of
`p299g_spray`, both pd modes, `cmp`), and `=64` is byte-identical to a build whose default was 64.

**2. Order-free table readers.** A delay-line object inside a signal sub-patch takes the per-graph order model
(`DelayPlan::build_hv_mode`), which does not place the signal send / receive / table classes (`HV_SEQ_OTHER_ORDER`). In
the pd modes a `tabreceive~`, `tabread~`, `tabread4~` or `tabosc4~` there is admitted when the patch has no
`tabwrite~` and no `tabsend~`: inside a DSP tick only the control side writes a table, between ticks, so where the reader
runs against the delay lines cannot change what it reads (Pd's `tabreceive_perform` copies the array at its place in the
DSP chain, `src/d_array.c`). Still refused, with its refusal text: the same patch with a signal table writer, every send /
receive / throw / catch there, and hvcc mode. Measured: the p301 rows (each reader beside an abstraction's delay line,
`tabreceive~` inside it, two lines, a reader indexed by the delay read), inf dB and line-exact in both pd modes.

**3. Root `$0` delay-line names.** The front end held the `$` arguments of `delwrite~` / `delread~` / `delread4~` / `vd~`
raw in the ROOT file (`pdtree.rs` `DOLLAR_HELD`; an abstraction's are resolved), so `delay.rs` `delay_args` refused the
`$`. In the pd modes the root's `$0` is resolved like any other atom (Pd's `$0` is the canvas's, `canvas_realizedollar`);
hvcc mode keeps the hold and its text (`corpus-errors` rows `herr32_e_dollar`, `herr33_h4_dollar`, hvcc mode only).
Measured: the p300 rows (each reader class, a reader and a writer in an abstraction fed the root's `$0-d` as `$1`, the
root's line beside an abstraction's own `$0-d` line, two lines, `d$0x`, a message-set delay, a root `$1-d` with no root
argument), inf dB and line-exact. The root's other `$N` resolve by the same rule as every root atom (`0` past the
arguments), so the hvcc-only rows' shapes build in the pd modes (irdiff `lifted`: the forms probe f82_dw08, `tests/patches/fbat/fbat-f82_dw08.pd`,
`clamp-ctl-probes/herr/h4_dollar.pd`).

**The irdiffs** (`--sel 'pipe|delwrite~|delread~|vd~'`, base 71ad976f): hvcc `differing-outside-new=0`; libpd and pdlang
`--allow-lift` each `new-rows=28 differing-new=68 lifted=32 differing-outside-new=0`. The 32 lifted comparisons are 8
patches x 4 kinds, the same in both pd modes: the two `$` names above (base: `delwrite~ (object 1) table name ... contains
`$``), and six probes whose `pipe` no rule bounds, capped with one warning each (base: `pipe` (object 8 / 13 / 17):
the queue's 64-message text, or `metro` (object 2): "needs hvcc's run-time message queue ..." with the queue's pipe text):
`fm11/probes/n75_tempo_pipe_ten_periods.pd`, `p75c_runtime_tempo_pipe_metro.pd`,
`fm13/probes/n77_pipe_feeder_no_clear.pd`, `p77b_timer_del_pipe.pd`,
`timer-pipe-probes/probes/j77a_timer_pipe_delay.pd`, `nj77_ts0_timer_zero_del_burst.pd`.

**Step 4, the box outlet ranks: done in section 12.** `pd_writer_first` decides a reader's `zerodel` by Pd's DSP sort of
the lowest common canvas. A sub-patch box is one object there, its signal outlets walked in outlet order (`ugen_doit`);
the S5 flattening keeps each signal `outlet~`'s outlet number (`Patch::outlet_ranks`), so a box's outlets are walked
in that order instead of every order being tried (sprayloops' `delread~` node 3 saw 5 boxes, more than the 720 orders
the old enumeration took). Then step 5: `pd ifft`'s `rifft~` and `tabreceive~` in a `block~ 512 4` region, and the
`block~ 1` canvas whose `vd~` takes three control `inlet`s (docs/DESIGN-block-unit.md section 6: a live control object
in a region is refused by name).

**The corpus patches at the end** (release build, both pd modes the same). sprayloops, `dev queue-diag --all`:

    coupling: a signal -> control edge: `env~` (node 88) outlet 0 -> `>` (node 99) inlet 0
    coupling: a signal -> control edge: `env~` (node 88) outlet 0 -> `mtof` (node 111) inlet 0
    queue: OK after the removals above

and its public compile: the two capped-pool warnings (nodes 94, 100), then

    sprayloops.pd: error: delread~ (node 3): under -fcompat=libpd or pdlang its delay follows Pd's DSP sort order, which
    depends here on the order of the signal outlets of 5 sub-patch boxes; too many orders to check

clickstrings1's first public-compile error (unchanged): `` `tabreceive~` (node 2097177): inside a signal sub-patch: hvcc
runs a sub-graph at its own place in its parent's signal order, which pdlang does not model for this order-dependent
class``. Section 12 moves both patches on.

## 12. Pd's DSP order in the pd modes, not hvcc's per-graph schedule; a sub-patch box's outlet ranks

**The rule.** In libpd / pdlang mode the reference is Pd, so a check that asks whether pdlang can prove hvcc's per-graph
signal schedule (S5: hvcc runs a sub-graph at its own place in its parent's signal order) does not apply there. Each
shape takes Pd's own DSP sort (d_ugen.c `ugen_done_graph` / `ugen_doit`), which pdlang already models per canvas
(`pd_dsp_order`, `pd_dsp_order_tab`, `pd_writer_first`); where Pd's order is still not known, the pd-mode refusal says
so and names no hvcc schedule. In hvcc mode every refusal below keeps its text, except the first two shapes, which hvcc mode
compiles in an assumed order with a warning (below the table), and a signal send / receive / throw / catch beside a
sub-patch delay line (section 13).

| Refusal (hvcc mode, text unchanged) | libpd / pdlang mode now |
|---|---|
| `hv_order.rs` `hv_snap_order`: two run-time-queue `snapshot~`s in a nested patch whose hvcc order is not proven (hvcc mode: compiled, warned) | `pd_snap_order`: the plan order, as for a flat patch (a Pd `snapshot~` outputs when banged); 2+ `print~` in Pd's DSP order |
| `sendrecv.rs` `sub_graph_reads`: signal sends of 2 names in one sub-canvas (hvcc mode: compiled, warned), an `s~` fed by a delay read, a root `s~` beside a sub-patch `r~`, a name in two graphs (hvcc mode: these three compile, section 13), ... | the root rules, then `pd_reads` decides every read with a connected writer by `pd_writer_first` |
| `delay.rs` `build_hv_mode`: a delay line in a signal sub-patch beside a signal send / receive / throw / catch / table object (hvcc mode: a send / receive / throw / catch compiles, section 13) | lowered; the delay reads take `pd_writer_first`, a signal table writer (`tabwrite~` / `tabsend~`) and its readers `pd_dsp_order_tab` (below the table) |
| `delay.rs` `pd_writer_first`: "too many orders to check" (> 720 box outlet orders) | a box's outlets are walked in outlet order (below); the enumeration is kept only for a box whose ranks are missing |
| `classes.rs` `check_sig_subpatch`: an order-dependent class inside a signal sub-patch | passes for `throw~` / `catch~` (`pd_reads`), `tabreceive~` (`tabsend_runs_first`), and `tabosc4~` / `tabplay~` when no signal table writer is in the patch; a `tabsend~` outside a reblocked canvas, and a `tabosc4~` / `tabplay~` beside a signal table writer, keep a pd-mode refusal naming Pd's sort |

**A signal table writer beside a sub-patch delay line (pd modes).** The delay reads and writes run in the per-sample
body in `hv_delay_seq`'s order with Pd's `writer_first` (`pd_writer_first`), and a pd-mode message-driven `tabwrite~`
records last in the sample, after every delay read and write. Its readers must run before it in Pd's sort
(`pd_dsp_order_tab`; a reader Pd runs after it is refused by eval/tabsig.rs, unless the writer runs before every reader
and a cut tick records it first, `tabw_early_readers`), and a `tabreceive~` takes its `tabsend~`'s input directly or a
tick late (`tabsend_runs_first`). Both orders come from Pd's one sort, so where a signal path couples them (a delay read
into the `tabwrite~`, a table reader into the `delwrite~`) the data dependence orders them in the sample as Pd does,
and where none does neither can change a value the other reads within the tick. Measured: the p335 rows of
`tests/cases/vanobj.mk` (a writer with no path, each coupling in both creation orders of the delay pair,
both couplings in one sub-patch, across two sub-patches, a `tabsend~` / `tabreceive~` pair) are inf and line-exact vs
libpd in both pd modes; `lower/delay/tabwrite_order_tests.rs` renders the coupled shapes as their flattened copies. A
`tabsend~` inside a plain sub-patch keeps the control layer's refusal (`check_sig_subpatch`); a writer and a delay line
inside one reblocked canvas are refused by the canvas rules (`block~ 32` holds a `delread~`, `block~ 1` a `tabwrite~`,
`block~ 128` a `delwrite~`), not by this order.

**Delay lines joined through a control path (pd modes).** A delay line's input chain, which `DelayPlan` uses to put a
read before the write it feeds (`build_reader_order`, `build_vd_order`, the per-graph `hv_delay_seq` and
`pd_link_reads`), follows in libpd / pdlang mode Pd's DSP connections only (`build_ancestors`, `pd_dsp_edge`): Pd
sorts a connection only when its source outlet is a signal outlet (src/g_canvas.c:1451, `canvas_dodsp`: `if
(obj_issignaloutlet(t.tr_ob, t.tr_outno)) ugen_connect(...)`), and drops one into `delread~` at load. A control
outlet (`snapshot~`'s float into a `sig~`, an `env~`'s, a `metro`'s bang) carries a message at tick granularity and
orders nothing inside the DSP chain, so a `delread~` -> `snapshot~` -> `sig~` -> `delwrite~` path is no part of the
writer's chain and that read keeps its own writer's place in Pd's sort (`pd_writer_first`; src/d_delay.c:284 and 407,
`x_zerodel` from `x_sortno`). hvcc mode keeps every edge in the chains. So two lines joined by a signal wire one way
and a control path the other (`delread~ b` -> `delwrite~ a`, `delread~ a` -> `snapshot~` -> `sig~` -> `delwrite~ b`),
at the root or inside a sub-patch, and a line whose read reaches its own writer only through a control path, build in
both pd modes in Pd's order; with every edge, the first was refused as a cascade "in hvcc's schedule" or as a cycle,
the last as a read before a write Pd runs first. Where the per-graph retry of a cascade still refuses in the pd modes,
its own cause is the refusal (no hvcc schedule named); its cycle text names Pd's sort. A true signal loop keeps Pd's
"DSP loop" refusal (`signal_loop_check`). Measured: the `dcc_` rows of `tests/cases/delcasc.mk` (both shapes at the
root in two creation orders, the cascade in a sub-patch, the cascade through `env~`, and two controls) are exact and
line-exact vs libpd in both pd modes; `lower/delay/delcasc_tests.rs` holds the plans. A delay line whose `dac~` is
inside the sub-patch with no `outlet~` keeps the refusal that its canvas tree is not known.

**One order for every caller; a fan-in beside a table reader.** `adc~`, `tabread~`, `tabread4~`, `tabosc4~`,
`tabreceive~` and `tabplay~`'s signal outlet are ordinary ugens of Pd's sort, so `pd_dsp_order` knows them as signal
sources for every caller (`pd_order_src`; `pd_dsp_order_tab` is the same order under the table callers' name): the
fan-in sum order (`resolve::pd_fanin_order`), the signal -> control clocks and the unit segments as well as the table
checks. A caller whose patch the model gives no order keeps its own, and for a fan-in that is the connection order: any
patch holding one of these classes once summed every fan-in in connection order, where Pd adds a fanned-in inlet's
sources as its sort schedules them (`ugen_doit`; sources with no signal connection in, newest first). Float addition is
not associative, so the two sums differ by an ulp now and then. Measured: euclidean_patterns1 (FFT corpus), whose
`[pd bass_synth]` feeds two `phasor~` and an `osc~` into one `hip~ 10` beside a `tabreceive~` / `tabread4~` phase
vocoder that amplifies the ulp, went from 88.45 dB to 139.24 dB vs libpd in libpd mode; the `peu_*` rows of
`tests/cases/eutick.mk` (the fan-in at the root, in a sub-patch, and with the reader as one of the sources) are inf and
line-exact in both pd modes (112-148 dB before); `lower/delay/fanin_tabsrc_tests.rs` renders a fan-in that cancels
exactly in Pd's order beside each reader.

**A fan-in sums in the order the sort walks its connections.** Pd adds a connection into a fanned-in inlet when
`ugen_doit` walks it (d_ugen.c ~1003-1050: the first sets the inlet's signal, each later one is `dsp_add_plus`ed onto
it), and the walk is depth first: a scheduled object walks its outlets in order, each outlet's connections newest first
(`ugen_connect` puts a new connection at the head of its outlet's list), and a destination whose last connection in is
walked is scheduled at once, its own connections walked before its source's next one. So when a source feeds a fan-in
from outlet 1 and, through objects its outlet 0 schedules, from outlet 0 too, the outlet-0 subtrees add first: keying
the sum by when each source is scheduled (`(chain position, outlet)`) put the outlet-1 add before them.
`delay::pd_dsp_walk` returns the chain order with the connections' walk order (`PdDspWalk::edges`, each canvas's walk
whole, then its sub-canvases' as their boxes are scheduled: every connection into one inlet is walked by the canvas
holding that inlet, so the list orders one fan-in's connections as Pd adds them); `SendRecvPlan::pd_walk` holds it and
`resolve::pd_fanin_order` sorts a fan-in by it, in both pd modes only (hvcc mode keeps `InletOrder`). A box's outlets are
walked in outlet order (`Patch::outlet_ranks`), so a sub-patch box with two `outlet~` behaves as an object with two
outlets. Measured: `harness/testdata/sigsub/probes/{n62_fanin_wrong_order,p62b_fanin_inlet_fanout,
p62e_fanin_inlet_fanout}.pd` (input 0 into `*~ 1048576` and `*~ -1048576`, both and input 1 into one `[pd mix]` inlet~:
Pd's `(b + a) + y` is y exactly) went from 37.08 dB to inf vs libpd in both pd modes, traces line-exact; the
`tests/cases/fanin.mk` rows (those three, a sub-patch box's two `outlet~` as the sources, the shape two canvases down)
are exact and line-exact in both pd modes and fail exact on the chain-position order;
`lower/delay/fanin_walk_tests.rs` renders the same shapes and checks the walk of the flat one. Seven OWL library rows
of the plibpd gate rose to inf in both pd modes (Cloud_Delay 128.51, sawcv8stamp 145.86, sawcvstnoamp 145.87,
5_oscillator 147.03, Filtremolo 150.20, Harmonic_Sweep 166.21, messydelay 195.64 dB before).

**hvcc mode: an assumed order, warned.** hvcc compiles both of the first two shapes (Quad_LFO's lfo-lich.pd and
EggBeater's grindy-lich.pd hit them), so hvcc mode compiles them in pdlang's best model of hvcc's schedule and emits the
`unproven-signal-order` warning (docs/CLI.md "Warnings"), which names the boxes and the order assumed; `-Werror=` of it
restores the refusal. A wrong guess shifts a value by one block against hvcc, which the parity gates show as a failing
row, never a silent pass.
- `hv_snap_order`: a pair of `snapshot~`s `HvGraphs::before` does not prove adds no constraint; the proven pairs and the
  plan-index tie rule give the order, and the warning names the first unproven pair, its cause and the order taken. A
  cycle in the proven pairs, or an internal failure of the model, stays an error.
- `sub_graph_reads`: connected sends of several names in one sub-canvas take hvcc's remap order (`remap_send_receive`,
  hv2ir `HeavyGraph.py`): the names in the order each was first registered (its first send / receive object), each
  name's `__varwrite~f` added at the end of its graph's dict, so after the kept objects and before the objects reduce
  re-adds. `HvGraphs::var_read_first` places a read first when the first leaf that reaches it is a kept leaf or the var
  write of a name before its own, and after its write when that leaf is a later name's var write or a replaced object.
  A read whose send is in another graph (a root `r~` of a sub-patch `s~`, or the reverse), and a `catch~` of several
  throws, are ordered by `HvGraphs::before` in the two objects' nearest common graph (`cross_graph_read`, section 13).
- Both lfo-lich.pd and grindy-lich.pd then MATCH hvcc in the plib report (aN=inf, the 502 trace lines of lfo-lich
  line-exact) and are in `harness/plib/gate-patches.txt`; their pd-mode IR is unchanged.

**The outlet rank.** Pd walks a box's signal outlets in outlet order (`ugen_doit`), its outlets numbered by x with the
later of equal x first in the pd modes (`canvas_resortoutlets`, the `lets` closure in `pdtree.rs`). The S5 flattening
records each kept signal `outlet~`'s outlet number in `Patch::outlet_ranks` (filled with `canvases`, nested canvases
included), and `pd_dsp_order_nested` / `pd_writer_first` sort a box's outlet groups by it (`rank_box_groups`). A
control `outlet` counts in the numbering, as in Pd.

**The control desugaring's vars.** The `sig~` that `control::desugar` puts in front of a binop's message-fed signal inlet
takes the next index of the whole patch, i.e. the LAST sub-canvas's range, for a binop inside a sub-patch: the DSP-order
models saw it as an object of that canvas, so its box looked like a box of many connected outlets (FmDronePoly: 7 groups,
5040 orders). `pd_moved_vars` places such a `sig~` (no signal connection in, every connection out into one other canvas,
none into a kept let) in its binop's canvas. The same fix at the source would be `desugar.rs` taking the next free index
of the binop's own canvas in the pd modes, as it does for the root (not done here: that file is not this change's).

**A delay line's feedback through `send~` / `receive~`.** Pd's sort has no connection from a `send~` to its `receive~`:
the `receive~` is a source, and it reads this block's buffer when the sort reaches the `send~` first, the previous
block's otherwise (`pd_reads`: `ReadKind::Alias` / `Block`). Pd's reader / writer order (`pd_writer_first`) follows from
the same sort, so a loop `vd~ -> send~`, `receive~ -> ... -> delwrite~` has the reader first when the `send~` runs first
(the `receive~` and the writer come after it), and the writer first when the `receive~` does. pdlang's per-sample body
takes an aliased `receive~` as its `send~`'s input of the same sample, so there the `vd~` is evaluated inside its own
writer's input, before the write, as in a direct feedback loop; the `written` flag of the flat pd order
(`build_vd_order`) followed the patch's edges only and read one sample older than Pd. `DelayPlan::pd_link_reads`, run by
`SendRecvPlan::build` once the reads are known, follows each this-block read (an alias, a `PdSum` element of this block)
as a connection from the writer to the read: a `vd~` that reaches its own `delwrite~` through one is read before the
write, and a `delread~` that reaches a `delwrite~` through one is loaded before the writes (it was evaluated inside the
write's input, where it has no value: a compiler panic). A previous-block read is no connection (its value is loaded at
the sample start). Only the flat pd order changes; hvcc mode and the per-graph order (a delay line in a sub-patch, where
`hv_delay_seq` already places each pd-mode read by `pd_writer_first`) do not. Not covered: a `vd~` that reaches ANOTHER
line's `delwrite~` only through an aliased `receive~` keeps the order of the lines' writes in the walk.

**The `sig~ 0` in front of a control-fed `lop~`.** `expand_lop_controls` (control/desugar.rs) puts a message-driven `sig~
0` in front of a `lop~` whose inlet 0 takes messages only, appended after the last box; Pd's `lop~` holds the float as its
inlet's scalar (`CLASS_MAINSIGNALIN`), so the `lop~` is a source of the sort at its own place. The rewrite records the
`sig~` in `Patch::tabosc_scalar_sigs` (the list of inserted nodes the DSP-order models drop, read in the pd modes only),
as `tabosc4~`'s scalar `sig~` is; counted as a Pd object created last, it sorted a `lop~ -> vd~` chain as if created last
(the reader first where Pd runs the writer first).

Measured (`harness/plibpd.py` via `ci/gate.sh plibpd`, both pd modes): the p349 rows (`tests/cases/vanobj.mk`) are
inf and line-exact vs libpd in both modes; the OWL library row TralfamadorianDelay (four lines, each closed
through `send~ FB-xx` / `receive~ FB-xx`) is 165.38 dB in both modes, not inf: from frame 5250 the
renders differ by one f32 ulp (1.46e-11 at 1.6e-4, `plibpd.py --first-diff`); its
libpd-mode host-send stamps differ, a separate cause in `queue_gen.rs`. A loop with a `*~` gain and a delay below 2 samples (`vd~`'s 1.00001
clamp, an inexact interpolation) is 388.73 dB, not inf, with the `send~` / `receive~` pair as with a direct edge.
The row `hp97k_lop_vd_host.pd` (a host-fed `lop~ 20 -> vd~` created before its `delwrite~`) is inf vs libpd in
libpd mode and 164.19 dB in pdlang mode (`vd-float` on its gliding delay).

**Measured** (release build):
- probes p304 (rows of `tests/cases/vanobj.mk`; 10 rows, refusals 1-3 and 5) and p305 (9 rows, box
  outlet ranks: writer on outlet 0 / 1, ties in x, nested boxes, three outlets, five boxes of three, a control outlet,
  three throws of one catch): the vanilla-object leg PASS, every row inf dB and line-exact vs libpd in both pd modes.
  Every row was refused in both pd modes before this change (p304 with the hvcc texts above, p305 with "pdlang does not
  know their order", "too many orders" or the catch~'s undecided read); the p304 rows stay refused in hvcc mode.
- `fmpd-gate` PASS in both pd modes, FascinationMachineIV@1s 146.53 dB -> inf; `plibpd-gate` PASS, 0 fell.
- unit tests `lower/delay/pdorder_tests.rs`: each lifted shape builds in both pd modes and keeps its hvcc text.
- irdiffs vs the base (release builds, the default rows and the delay / send / table / `snapshot~` / `outlet~` selector):
  hvcc mode identical outside the new probe rows. In both pd modes 2 rows are lifted (`delsr` ds24,
  `fm7` e71b; inf dB vs libpd) and 12 rows that compiled before move: FascinationMachine I-V (inf dB vs libpd,
  IV up from 146.53 dB; for I / II / V the box outlet ranks together with the desugared-var placement move them), the six
  nested `snapshot~` probes (the plan order; driven by a `metro` they stay line-exact vs libpd before and after)
  and `tests/cases/vanobj.mk`'s p294g (inf dB before and after).

**The patches** (`harness/plibpd.py`, 94 x 512 frames, both pd modes):

| patch | libpd | pdlang |
|---|---|---|
| FmDronePoly/Fmdronepoly.pd | inf dB, trace line-exact | 171.13 dB |
| Quad_LFO/lfo-lich.pd | inf dB, 502 trace lines line-exact | inf dB |
| quadsine/quadsine.pd | inf dB (trace: Pd's 2 console posts only) | 154.05 dB |
| EggBeater/grindy-lich.pd | inf dB | inf dB |

sprayloops (the FFT corpus) passes every delay-order check and stops at a blocker outside this change: `block~ (node
4194316) is a block unit, and a patch with a block unit does not build a signal -> control object yet` (`pd ifft`, `block~
512 4`, beside the `env~` couplings `dev queue-diag --all` lists). clickstrings1 compiles in both pd modes. A
`tabsend~` in a plain sub-patch of the root builds in the pd modes, ordered against its table's `tabreceive~` by the
nested DSP sort (the `tspl_*` rows of `tests/cases/tsplace.mk`).

clickstrings1's run-time-queue blockers, both pd modes: its two `snapshot~` beside an `env~` and its root `until` (an
unrolled loop past the depth cap) are lifted (docs/DESIGN-control-runtime.md section 87); `dev queue-diag --all` gives
`queue: OK`. Its table writers beside the sub-patch delay lines (the root `tabwrite~ $0sample2`, `pd pvoclooprandom`'s
`tabwrite~ $0-sample`, `pd pddocpvoc`'s two `tabsend~`) build in Pd's order (above), and its first rows, both pd
modes, are the `vd~` of each `block~ 1` resonator (`pd reson-a` ... `reson-d`) in a cut tick: docs/DESIGN-block-unit.md
"`vd~` in a cut tick".

**Other "order not modelled" refusals reachable in the pd modes, not treated here:** `hv_dac_order` (3+ connections adding
into one output channel, called from `lower/build.rs` in every mode), and the cross-canvas name rules of
`sub_graph_reads` that `pd_reads` overrides (no pd-mode text left).

## 13. hvcc mode: a signal bus beside a sub-patch delay line, and a root-file `$0` delay-line name

**The assumed order.** In hvcc mode a delay line inside a signal sub-patch takes hvcc's per-graph order (`hv_delay_seq`,
`HvGraphs::before`); a signal send / receive / throw / catch anywhere in the patch does not refuse it
(`build_hv_mode`). Two orders are then combined without being proven together: the delay-line reads and writes run in
their own graph's order, and each bus object in the order of its own model (`SendRecvPlan`: the root rules, or
`sub_graph_reads` inside a sub-canvas). The bus object can only change what the delay lines compute, or the reverse, through
a signal path, so:
- a bus object that shares no path (any connection, either direction) with a delay-line object is order-free: no warning
  (quadsine's unconnected `throw~` / `catch~`);
- a bus object on the path of a delay-line object (feeding its writer, fed by its reader, or a loop through the bus) is
  `coupled`: the plan compiles with ONE `unproven-signal-order` warning, placed at the first delay-line object of the
  order, which names the coupled bus objects and the delay-line order taken (`delwrite~` (object 1), then `vd~` (object
  3)). `-Werror=unproven-signal-order` refuses the patch, `-Wno-` silences it.
- Where a connected `s~` / `send~` / `throw~` is itself a leaf that decides the delay-line order, it is that graph's
  var leaf (section 8: after the kept leaves, before the replaced ones), and hvcc mode compiles the shape (row
  `hvbus-bell`); in the pd modes `HvGraphs::before` keeps the two leaf classes. A `tabosc4~`, a `tabplay~`, a
  `tabsend~` / `tabreceive~` or an `expr~` beside a sub-patch delay line keeps the refusal text of section 12's table.
  The pd modes are unchanged (Pd's DSP order, section 12).

**A signal bus across graphs (hvcc mode).** hvcc's `remap_send_receive` (hv2ir `HeavyGraph.py`) removes every signal
send and receive: a connected send's input moves onto a `__varwrite~f` `add_object`ed to the send's graph, and each
receive's outlet connections onto a `__varread~f` added to the receive's own graph (`__add~f` over one read per send
when a name has several). The var write is a leaf of its graph (section 8's var class), the var read a root placed at
the first leaf of its graph that reaches it, and a sub-patch is one kept object of its parent that runs at its place.
So a read and a send in different graphs are ordered in their nearest common graph by `HvGraphs::before(read, send)`
(`SendRecvPlan::cross_graph_read`): the read runs before the write (`Delayed`, the previous sample) or after it
(`Alias`, the current sample). An `r~` of two sends sums their current samples (`Sum2`), a `catch~` mixes its throws
(`Mix`), one flag per throw; an `r~` of two sends with one written after it, 3+ sends, or a pair `before` does not
prove (both first reached from one leaf, a leaf of a class it does not classify), is refused with that cause
("`r~` (node N) `x`: its signal send `s~` (node M) is in another graph, and hvcc's order of the two is not proven:
..."). `throw~` / `catch~` inside a signal sub-patch pass the S5 class check in hvcc mode, as `s~` / `r~` do
(`hv_ordered_tab_class`). The send-chain refusal of `sub_graph_reads` (a delay-line object in an `s~`'s input chain)
is lifted in hvcc mode: the var write and the delay-line reads and writes are ordered by the one model.
Rows `tests/cases/hvbus.mk` (each `exact` and `trace` vs hvcc's C, native and wasm32): `hvbus-bell` (the `s~` leaf
above, its root `r~` after the sub-patch), `hvbus-root` and `e71b_sr_root_and_sub` (a root `r~` placed by the root
`dac~`, after the sub-patch: the current sample), `hvbus-early` (a root `r~` into a sub-patch placed before the
writing one: the previous sample), `hvbus-throw`, `hvbus-mix` (a root `catch~` between two throwing sub-patches: one
current, one previous sample), `hvbus-names` (two names from one sub-patch, and a root `s~` read in a sub-patch that is
a kept leaf of the root: read first), `hvbus-echo` (a feedback bus through a delay line in one sub-patch). The pd
modes keep their rules (section 12).

**The table objects.** `tabwrite~`, `tabread~` and `tabread4~` beside a sub-patch delay line compile, with no warning
(`HV_TABLE_ORDER`). Nothing is assumed: a table object reads or writes only its table and a delay-line object only its
line, so the two orders can meet only along a signal path, which the per-sample body follows as a data dependence
(hvcc's per-graph order also runs a producer before its consumer); the writer's place against its readers is hvcc's
(`hv_tabw_table`, `HvGraphs::before`, as without a delay line); hvcc under `HV_SIMD_NONE` runs each object one sample
at a time, so the per-sample order is the whole story. The one place the emission order matters is a writer whose
readers run after it: a reader of its table that feeds a delay-line object's signal input (a `delwrite~`'s, a `vd~`'s
or `delread4~`'s delay time) is evaluated in the sample's delay-line block, so the writer is stored before that block
(`lower/abi.rs`, `DelayPlan::reads_in`), unless its input reads a delay line, which needs the block first: then it is
stored after it, and `hv_tabw_table` refuses the shape where one of its readers also feeds a delay-line object ("its
input reads a delay line, and its reader (node R) feeds the delay-line object `delwrite~` (node D): pdlang evaluates
that object's input before the writer stores the sample"). ChiptuneGroovebox_v2 has the first shape (a root
`tabwrite~ sampleA`, its `tabread~` in `[pd VoiceA]` into the echo's `delwrite~`; `tests/cases/tabsighv.mk` p359a).

**`$0` in a root-file delay-line name.** hvcc's root graph is built with the args `[$0]` (PdParser.py `graph_from_file`:
`__DOLLAR_ZERO` starts at 1000 and is incremented per graph file, so the root's is 1001) and a sub-canvas inherits its
parent's args (`graph_from_canvas`), so `\$0-x` names one table, the same at the root and in its sub-patches. The front end
(`pdtree.rs`, the `held` atoms of `DOLLAR_HELD` classes) resolves a root-file delay-line name in hvcc mode when its only
`$` form is `$0` (`only_dollar_zero`); `$1`, or `$0` beside `$1`, stays raw and the delay plan refuses it with its
"dollar-argument names are not supported" text (`harness/corpus-errors.txt` rows `herr32_e_dollar`, `herr33_h4_dollar`).
An abstraction's `\$0-x` was already resolved per instance: two instances keep two lines (`s6_guard_narrowed`).

**Measured** (release builds):
- probes `harness/testdata/hvorder/probes/` p325a-h (`gen_probes.py`): a sub-patch `delwrite~` / `vd~` with
  `catch~` feeding it and `throw~` fed by it, the same with `r~` / `s~`, the two creation orders of the bus objects and of
  the delay-line objects, a feedback loop through `throw~` / `catch~`, quadsine's unconnected pair, and a `$0` line at
  the root and in a sub-patch: `ci/probe.sh` every row inf dB vs hvcc, native and wasm.
- quadsine (`ci/gate.sh plib --only quadsine`): `hvcc: compiles | pdlang: MATCH natH=MATCH descN=MATCH aN=inf aW=inf`,
  report-only: gating it needs its patch-level limits in the inexact leg (`harness/testdata/inexact/patch-limits.tsv`;
  under `-fmath=host` its render moves to 0.4-1.4 dB SER against the default build); `harness/blockers.py --mode hvcc`:
  compiles, no row.
- irdiffs vs the base (default rows): hvcc mode `differing-outside-new=0` (only the 8 new probe rows, refused before);
  libpd mode `differing=0`.
- the table objects: the rows `tests/cases/tabsighv.mk` p359 (an order-free pair, a writer in the delay line's
  sub-patch, a writer recording a delay read, a reader before its writer into a `delwrite~`), each `exact` and
  `trace` vs hvcc's C, native and wasm32; hvcc irdiff `differing-outside-new=0` (only the new rows); the libpd and
  pdlang irdiffs over the table and delay classes `differing=0`.

## 14. The pd-mode ring (libpd / pdlang mode)

How a pd-mode delay line is laid out and read, as built (`crates/pdlang-codegen/src/lower/delay.rs`: `pd_cap_at`,
`pd_size_ir`, `PD_RING_EXTRA`, `PD_VD_GUARD`, `pd_ring_base`, `pd_mirror_index`, `pd_vd_ir`; the writer and the
`delread~` read in `lower/abi.rs`'s per-sample body). hvcc mode's lines are section 5's and do not use any of it.

**Size.** Pd's line holds `c_n = round_up4(max(1, (int)(ms * sr * 0.001f))) + n` samples (section 9; `n` the block the
line's objects run at: 64, or `N` in a `block~ N` canvas below one tick). pdlang writes one sample at a time, so its
ring holds `S = c_n + PD_RING_EXTRA` = `c_n + 2` samples: a `delread~` of the full `c_n` that Pd runs before its
writer, and a `vd~`'s 4-point window one sample short of it after the sample's write, both fit. `S` is computed at init
from the run-time sample rate and capped at the compile-time max sample rate's `S` (`pd_size_ir`). The ring index of
the next write is the write head `w`; each sample the writer stores its input at `w`, then `w = w + 1 == S ? 0 : w + 1`.

**The guard.** A line that a pd-mode `vd~` / `delread4~` reads keeps `PD_VD_GUARD` = 5 words before its ring, as Pd's
line keeps `XTRASAMPS` = 4 before its own (`src/d_delay.c` at f009fd8d, `sigdelwrite_perform` 125-170): ring index `j`
is `buf[5 + j]`, and `buf[5 - g]` (`g` = 1..5) is a copy of ring index `S - g`. The writer stores each sample twice, at
`w` and at `pd_mirror_index`'s `w >= S - 5 ? w - S : w` (both relative to `buf + 5`): the copy for the ring's last 5
samples, else the same word again (no branch). The buffer is `cap + 1` words with `cap = c_n + 2 + 5` at the max sample
rate (`pd_cap_at`), and `pd_size_ir` caps `S` at `cap - 5`, so the ring and its guard always fit. Every pd-mode line gets
the 5 extra words (the capacity does not know its readers); only a line a pd-mode `vd~` reads moves its ring to
`buf + 5` and stores the copy, and its `delread~` readers index from the same base. A line no pd-mode `vd~` reads keeps
its ring at `buf[0]`.

**The read.** `vd~` is Pd's `sigvd_perform` (342-391): per sample `delsamps = sr_ms * in - zerodel`, clamped to
`[1.00001, c_n - n]`, plus `fn = n - 1 - i`; `idel = (int) delsamps`, `frac = delsamps - idel`; Pd reads `bp[-3] ..
bp[0]` for `bp = wp - idel`, after one test `bp < vp + XTRASAMPS ? bp += c_n`. In pdlang's ring the window's newest
sample `a = x[t + 1 - m]`, `m = idel - fn + zerodel`, is at ring index `w - m - written + 1` (`written`: the body
stored this sample's input before the read). That index plus `S` lies in `[2, 2S - 1]`, so one test wraps it into
`[0, S)`, Pd's single test; `b`, `c`, `d` are the ring samples 1, 2, 3 before it, read at fixed offsets from `a`'s
address, the guard copy when the offset goes below index 0. The interpolation is Pd's (`pd_vd_ir`'s float part).

**Cause A, the newer slot.** At tick 0 with `delsamps` in `[limit - 1, limit]` Pd's window reaches past its
`c_n`-sample line: its `c` (when `idel >= c_n - 1`) and `d` (when `idel >= c_n - 2`) read the slot's sample `c_n`
later in time, which in pdlang's ring is 2 (`PD_RING_EXTRA`) indices further back. With the reader first those reads
are at `a - 4` and `a - 5`, still inside the guard, chosen per sample by one compare each; with the writer first Pd's
sample there is `x[t + 63]`, which a per-sample body has not computed, so that order reads the in-time sample (the known
deviation of `pdvdband_tests` `writer_first_band_differs_only_at_tick_zero`).

**The tick index.** `fn` needs the sample's index `t` in Pd's 64-sample tick, kept across calls in one state cell
(`pdvd_tick`). Off a cut tick the sample loop holds `fn = 63 - t` itself in a register: `63 - t` of the cell at the
call's first sample, stepped `(fn - 1) & 63` after each sample, written back as `63 - fn` at the call's end; the read
takes it as it is (`PdTick::Down`; in a `block~ N` canvas below one tick, `fn & (N - 1)`, as `N` divides 64). The mask
keeps the counter exact across ticks, host calls and runs of any length, and opaque to LLVM's loop strength
reduction. A cut tick reads and advances the cell per sample (`PdTick::Index`, its early segments the loop counter).

**Cut ticks.** A `vd~` that a cut tick's segment before the last evaluates (`PdVdInst::ahead`) reads before the tick's
writes, from the tick start's head plus the sample's place in the tick; the same index range and the same guard hold.

**Checked.** `lower/delay/pdvdguard_tests.rs`: rings of 82, 114 and 210 samples, delays swept through both clamps and
the band, both orders, a `vd~` in its own writer's chain, a `block~ 32` canvas and a cut tick, through the ctx ABI at
host blocks of 64, 512 and 37 samples, each bit for bit against a port of Pd's `sigdelwrite_perform` +
`sigvd_perform` at the canvas's block length. `lower/delay/pdvdrun_tests.rs`: the same reference with a host message
into the delay time at samples 1, 31, 63 and 64 of a tick (pdlang mode's block loop splits there), both orders, 1 ms
and 10 ms lines, the root canvas and `block~ 32` / `block~ 16` canvases, host blocks of 64, 37 and 1 samples.
