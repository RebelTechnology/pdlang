# DESIGN — hvcc's control layer for loadbang-driven patches

Status: design and executable model; implemented (section 8), with the additions of section 9. Model: `harness/control_model.py` (deleted with the `ci/run.sh model` tier; readable as `git show 3539ec72:harness/control_model.py`).
Paths are under `upstream/hvcc/hvcc/`; `static/` = `generators/ir2c/static/`. All on the `HV_SIMD_NONE`
build both oracles use (`harness.py`, `emcc_oracle.py`), so `HV_N_SIMD = 1`.

## 1. What hvcc does (read from the source, then proven by the model)

| object / mechanism | hvcc behaviour | evidence (file:line) |
|---|---|---|
| dispatch time | before computing absolute sample `t`, every queued message with `ts < t + 1` is delivered (`nextBlock += HV_N_SIMD; while (mq_hasMessageBefore(&mq, nextBlock))`). Per **sample**, never per block. | `generators/ir2c/templates/Heavy_NAME.cpp:211-218`, `static/HvMessageQueue.h:68-70` |
| queue order | sorted by `ts`; equal `ts` is FIFO by insertion (a new message goes after every message with `ts <=` its own) | `static/HvMessageQueue.c:82-122` |
| `loadbang` | `[r __hv_init]`; the ctor schedules ONE bang at `ts 0` → delivered before sample 0 | `interpreters/pd2hv/libs/pd/loadbang.pd`, `templates/Heavy_NAME.cpp:66-68` |
| propagation | synchronous, depth-first function calls (`cMsg_*_sendMessage` → `sLine_onMessage`); the incoming timestamp is copied to every derived message | `generators/ir2c/ControlMessage.py:51-80` |
| `[t ...]` | `sequence` → per-outlet casts wired **right to left** (`for i in range(num_outlets - 1, -1, -1)`); `a` passes the message, `b` makes a bang, `f` forwards a float and DROPS anything else | `core/hv2ir/HLangSequence.py:42-66`, `static/HvControlCast.c:19-36`, `interpreters/pd2hv/PdTriggerObject.py:36-46` |
| `msg` | literals emitted as `msg_setFloat(m, i, {float(e)}f)` (C float literal of Python's repr); `$N` = `msg_setElementToFrom(m, i, n, N-1)` (copies type + value of incoming element N-1) | `ControlMessage.py:57-66`, `static/HvMessage.c:136-144` |
| `del <ms>` | `libs/pd/delay.pd`: `[__switchcase stop]`; `stop` → `clear`; anything else → `[t b a a]`: `clear` all pending, then a float sets the delay, then a bang is scheduled at `ts + delay`. Right inlet float sets the delay. Fires a bang with the scheduled `ts`. | `libs/pd/delay.pd`, `static/HvControlDelay.c:25-83`, `ControlDelay.py:38-43` |
| ms → samples | `(hv_uint32_t)(hv_max_f(0.0f, ms) * sampleRate / 1000.0)` — float `ms`, **double** `sampleRate`, truncation | `static/HeavyContext.hpp:39`, `static/HvControlDelay.c:20,70` |
| `line~` state | `n` (i32 samples to go), `x` (f32 current), `m` (f32 slope), `t` (f32 target), all 0 at init | `static/HvSignalLine.h:26-35`, `HvSignalLine.c:35-39` |
| `line~` ramp `<v> <ms>` | `x = (n > 0) ? x + m : t; n = (int)ms2samples(ms); m = (v - x) / (float)n; t = v` (`0 ms` → `m = ±inf/NaN`, IEEE, no trap) | `static/HvSignalLine.c:76-81` |
| `line~` jump `<v>` | `n = 0; x = v; m = 0; t = v` | `HvSignalLine.c:99-104` |
| `line~` `stop` | `x = (n > 0) ? x + m : t; n = 0; m = 0; t = x` | `HvSignalLine.c:132-137` |
| `line~` per sample | `out = (n < 0) ? t : x; n -= 1; x += m` — the ramp is **accumulated**, and the sample at `n == 0` is `x` (e.g. 880.19 for a 110→880 ramp), the target only from `n < 0` | `static/HvSignalLine.h:74-78` |
| `line~` inlets | `sLine_onMessage` ignores `letIn`: the right inlet behaves like the left | `HvSignalLine.c:44-46`, `libs/pd/line~.pd` |
| `phasor~` signal freq | `__phasor~f`: `f2sc = (float)(2^32/sr)`; per sample `out = bits((phase>>9)|0x3F800000) - 1.0f; phase += (int)(in * f2sc)` (u32 wrap) | `static/HvSignalPhasor.c:94-98`, `HvSignalPhasor.h:102-107` |
| `phasor~` control freq | `__phasor_k~f`: `inc = (hv_int32_t)(f * (2^32/sr))` (double), set at init from the arg and on every float into inlet 0; `out` as above, `phase += inc` | `HvSignalPhasor.c:60-79,117-141`, `HvSignalPhasor.h:129-134` |
| `phasor~` phase inlet | wrap `p` into [0,1] in float, `phase = (hv_uint32_t)(p * 2^32)` | `HvSignalPhasor.c:102-115,127-136` |
| output | `O = 0; __hv_add_f(B, O, O)` → `out = y + 0.0f` per channel | generated `Heavy_heavy.cpp` `process()` (scratch copy) |

Generated C for the two verbatim patches confirms the order: `test-line.pd`'s `cReceive___hv_init` calls `del 750`, `del 500`,
`[0(`, `[1 2000(` (outlets 3→0); `test-phasor-signal.pd`'s calls `[110(`, `[880 500(`, `del 750` (outlets 2→0).

## 2. The model and what it proves (all numbers in the evidence file)

`harness/control_model.py` is a ~600-line stdlib interpreter of exactly the table above (float32 via `struct`, msg
literals via an exact decimal → binary32 rounding of `repr(float(e))`). It refuses anything it has not verified
(control fan-out, >1 loadbang, subpatches, symbols other than `stop`, signal fan-in to a dac channel, ...).

- Verbatim `test-line.pd`, `test-phasor-signal.pd` (task) and `test-phasor-control.pd` (bonus) × 4 geometries
  (48000/480/100, 48000/64/750, 44100/37/1200, 44100/1/44100): **12/12 rows, 0 differing samples vs native hvcc AND vs
  the emcc oracle** (emcc == native hvcc too).
- hvcc's committed goldens: `test-line.golden.wav` and `test-phasor-control.golden.wav` (48000/480/100, f32 WAV):
  **0 bit-differing samples** (max |Δ| 0.0).
- 7 fresh probes × the same 4 geometries: **28/28 rows, 0 differing vs native and emcc** — mid-block `del 7.3`, a
  block-boundary `del 10` chain with a `del 0` (queued AFTER the synchronous chain at the same `ts`), retarget mid-ramp +
  `stop` + two `0 ms` ramps (inf and NaN slope), `t` order, `$1 $2` + a float into `del`'s left inlet, `line~ → phasor~`
  with a phase reset and a negative-frequency retarget on 2 channels, a re-triggered `del` (clear → only one event).
- Discrimination (mutants of the model, each vs native hvcc): `del` +1 sample differs on all 9 patches that have a
  `del`, 4/4 geometries each (63 … 42 640 samples); `t` left-to-right differs on test-line, test-phasor-signal, p4, p6
  (4/4 each; 0 elsewhere, where the fired messages commute); retarget from `x` instead of `x + m` differs on test-line,
  p2, p3; target-at-`n <= 0` differs on test-phasor-signal and p1, p2, p3, p5, p6, p7. Every patch is hit by ≥ 1 mutant
  on 4/4 geometries. The model is not matching trivially.
- Closed-form ramp check: `x0 + k*m` (double or float32 product) differs from hvcc's accumulated `x += m` on 23 985 of
  24 000 samples of test-line's first ramp — **pdlang must accumulate**, not compute `x0 + k*m`.

## 3. Verdict: a loadbang-only control graph IS a static event schedule

For the subset {loadbang, msg, t, del, line~, phasor~ inlets, dac~} no control object reads a signal and nothing
enters at runtime, so the control layer is a pure function of **(patch, sr)**:

- `schedule_render()` runs the control graph alone to an event list `[(ts, target, inlet, message)]`, then renders the
  signal graph by applying that list before sample `ts` — **0 differing vs the full model on all 40 rows**.
- The event list is **identical across block sizes** at the same sr (all 20 patch × sr pairs) — `HV_N_SIMD = 1`
  dispatch makes block size invisible. E.g. test-line @48k: `(0, [0])`, `(0, [1 2000])`, `(24000, [1 500])`,
  `(36000, [1])`; @44.1k: 0, 0, 22050, 33075.
- It is an **event list, not a closed form**: offsets are `Σ ms2samples(d_i)` along the `del` chain (double math, sr
  dependent → computed in `pdlang_init(ctx, sr)` exactly like the delay sizing (`docs/DESIGN-delay.md`); compile-time only for a fixed
  sr); the message *operands* are compile-time float32 literals; the line~ *slope* is runtime arithmetic on the
  accumulated `x` at the event sample (cheap, done by the event's state update — no queue).
- Equal-`ts` order: synchronous events of one instant first, in depth-first order; then queued events by insertion
  order. For delays fired directly from the loadbang chain (depth 1 — all three verbatim patches) insertion order =
  the compile-time depth-first order, so the order of a tie is sr-independent. Deeper chains (a `del` triggered by
  another `del`, probe p2) are still deterministic but their tie order depends on the parent's rank at the runtime sr.

## 4. Minimal pdlang machinery

1. **Front end**: parse `#X msg`, `loadbang`, `t`, `del` into a control graph; at compile time walk it from the loadbang
   bang (depth-first, `t` right-to-left, `del` clear/set/schedule) into a static list of events
   `{chain: [delay ms literal...], target: line~/phasor~ cell, op: jump|ramp|stop|freq|phase, f32 operands}`.
2. **State cells**: per `line~` `n:i32, x:f32, m:f32, t:f32`; per signal-rate `phasor~` `phase:u32` (+ k-rate `f2sc`);
   per message-driven k-rate `phasor~` `phase:u32, inc:i32`; one absolute sample counter `now:u32`, one event cursor
   `ev:u32`, and `ev_ts:u32[E]` (offsets for the init sr).
3. **`pdlang_init`**: zero the cells, compute `ev_ts[k] = Σ (u32)(fmaxf(0, ms_f32) * sr / 1000.0)` (f64), apply every
   `ts 0` event in table order (the loadbang instant) — so `process` never sees a `ts 0` event.
4. **`process`, per sample**: `while ev < E && ev_ts[ev] <= now: apply(ev++)` (a compile-time-unrolled `switch`; E is
   small), then the line~ kernel `out = n < 0 ? t : x; n -= 1; x += m` and `phasor~`; `now += 1`. A block-splitting
   variant (run the vector loop up to the next `ev_ts`) is an optimisation for later; bit-identical either way.
5. Every op in hvcc's type and order (float32 `(v - x) / (float)n`, IEEE inf/NaN on `0 ms`, `(int)` truncations).

**ctx ABI impact: additive only**: the new cells are allocated only in patches that reach a
`line~`/message-driven `phasor~`, appended as new groups after the existing layout; patches without control keep a
byte-identical IR and the same `pdlang_ctx_size()`. `now` wraps at 2^32 samples (~24.8 h at 48 kHz) exactly like hvcc's
`hv_uint32_t` timestamps. `pdlang_render` (alloca path) gets the same cells as allocas.

## 5. Out of a static schedule

Runtime input (`hv_sendMessageToReceiver`, `r` from the host, `bng`/GUI with inputs, `adc~`, parameters); control that
reads signal (`env~`, `snapshot~`, `threshold~`, `bang~`); control OUT (`print`, `s` to the host); tables (`table`,
`tabwrite~`, `tabread`); `metro`/self-retriggering `del` loops (unbounded schedule — would need a periodic rule);
`random`, arithmetic/`f`/`i`/`pack`/`route`/`sel`/`spigot` (need value computation, not yet modelled); symbols other
than `stop`; control fan-out (Pd's order for that is not verified here); more than one `loadbang` (relative order
unverified); deeper `del` chains with possible ties (until modelled, see §3).

## 6. Unknowns (stated plainly)

- **SIMD builds** (`HV_SIMD_SSE/AVX/NEON`) use different line~/phasor~ code (`x + 3s` lane setup, `x + m/4` on
  retarget, 4/8-sample dispatch granularity) — NOT modelled or measured; both oracles are `HV_SIMD_NONE`.
- **`hv_sendMessageToReceiver`** timestamps (`blockStartTimestamp + delayMs*sr/1000`, `HeavyContext.cpp:114-120`) are
  block-quantised for host input — irrelevant to loadbang graphs, not exercised.
- Control fan-out order, multiple loadbangs (`priority` arg), `$0`, symbol atoms, `del` time units (`del 1 2 msec`):
  not verified. `__HV_DELAY_MAX_MESSAGES` overflow: not exercised.
- ARM/Cortex-M hvcc build of these patches: not run (the model is target-independent; float32 ops only).

## 7. Proposed task

The task that built the static schedule; what it built is section 8.

## 8. Implemented — what landed, what still hard-errors

`crates/pdlang-control/src/control/` (compile-time schedule) + `crates/pdlang-codegen/src/lower/` (`CtlRt`, `build_ctl_rt`,
`emit_rt_ops`, `Signal::Ctl`, `Signal::PhasorSig`); layout in `docs/STATE-ABI.md`.

- **Front end.** `pdparse` keeps a `msg` record's body tokens (`Node::body`). `ControlPlan::build`
  engages only for a patch with `msg` / `loadbang` / `t` / `trigger` / `del` / `delay` / `bng` / `line~`
  or an edge into a `phasor~`; any other patch returns `None` and lowers byte-identically. An edge is a
  MESSAGE edge iff its source is not a `~` object; message edges are validated separately from signal
  edges (a message edge into a signal-only object is a hard error).
- **Compile-time schedule.** The loadbang bang is propagated depth-first (`t` right to left, casts
  a/b/f, `$N`, literals rounded as hvcc's `{float}f` C literal, `del` clear / set / schedule, `line~`
  ramp / jump / stop, `phasor~` frequency / phase). Every scheduled `del` bang is a *dispatch* with its
  parent dispatch, its insertion rank in the parent and its ms (f32); each dispatch is then propagated
  the same way. All message VALUES are compile-time constants.
- **Runtime order = hvcc's queue, at the runtime sr.** `pdlang_init` computes each dispatch's
  `ts = ts(parent) + ms2samples(ms)` and selects the delivery order by (ts, rank of the parent,
  insertion rank) — exactly the queue's FIFO-on-equal-ts pop order, for ANY depth. So the depth-2
  chain of probe p2 (a `del 0` queued behind the synchronous message of the same instant) is
  supported and proven (0 differing, 4 geometries), not refused.
- **State / per sample.** Exactly section 4 (cells `now`, `ev`, `sts[D]`, `ord[D]`, per line~
  `n x m t`, per message phasor~ `inc`; signal-rate phasor~ `f2sc`); ops in hvcc's types and order;
  the root dispatch is applied at init. No runtime message queue, no host message input, no public
  CLI change.
- **Measured:** the 3 verbatim tests and the 7 probes × 48000/480/100, 44100/37/300, 48000/1/3000,
  96000/64/500: native render + ctx (partition 1,7,64,480,13) 0 differing vs native hvcc, wasm render +
  ctx 0 differing vs emcc, pdlang == `control_model.py` on all 40 rows, ARM hard-float link OK with
  0 `.f64` and every `double` op in `entry` / `pdlang_init`. Mutants (`del` +1 sample, `t` left to
  right) fail on 9/10 and 4/10 patches.
- **Still hard errors (rc 15, `control: ...`):** everything in section 5 except deeper `del` chains:
  runtime / host input (`r`, `adc~`, GUI atoms, a `bng` with an input or a send/receive name),
  control reading a signal (`env~`, `snapshot~`, `threshold~`, `bang~`, any signal edge into a control
  object), control output (`print`, `s`), tables, `metro` / `pipe` / timers, value objects (`f`, `+`,
  `sel`, `route`, `pack`, `random`, ...), symbols other than `stop` (incl. `set`), `$0`, message boxes
  with `,` / `;`, control fan-out, more than one `loadbang`, a `del` touched from more than one dispatch
  (self-retriggering / re-armed by a later `del`), `del` time units, `line~` creation args, `t` casts
  other than a/b/f, messages into a signal-rate `phasor~`'s frequency inlet, a signal into `line~` or
  a `phasor~` phase inlet, more than 64 scheduled bangs. (A phase that wraps to exactly 1.0, C UB, was refused here too;
  hvcc mode lowers it as phase 0, docs/HVCC-SCOPE.md "Phase messages".)
- **Not modelled:** the SIMD hvcc variants (section 6). `dac~` channel args: section 9.

## 9. Implemented — `dac~` channel args + `sig~` / `osc~` messages

Layout: `docs/STATE-ABI.md`.

- **`dac~` args.** hvcc: `PdAudioIoObject.py:47-51` (args parsed with `int()`; none = `[1, 2]`),
  `HLangDac.py:37` (one inlet per arg), `HLangDac.py:46-50` (inlet i → one `__add~f` into output buffer
  `args[i] - 1`, only for a connected inlet), `HeavyGraph.py:198-202,894` (`numOutputBuffers = max(channels)`).
  Generated C confirmed: `dac~ 2` → 2 buffers, `O0` only zeroed, inlet 0 added into `O1`; `dac~ 2 1` →
  inlet 0 into `O1`, inlet 1 into `O0`. pdlang (`lower::dac_channel_map`) feeds L / R from the inlet whose
  arg is 1 / 2, keeping the `s + 0.0f` accumulation and the cascade fan-in order of that inlet.
  The no-arg, `dac~ 1` and `dac~ 1 2` maps are the identity (IR byte-identical). Several inlets on one
  channel (`dac~ 1 1`) each add into it, in every mode. hvcc mode: hard errors for a channel outside 1..2,
  a non-integer arg (`2.0`, `left`: hvcc's `int()` refuses them too), and an edge into an inlet the args do
  not create; three or more adds into one channel take hvcc's order (`hv_dac_order`; two adds commute bit
  for bit), refused where it is not proven (two adds of one `dac~` are a Python set in hvcc). libpd / pdlang
  mode reads an arg as Pd does (src/d_dac.c `dac_new` / `adc_new`: the atom's float truncated toward 0, a
  symbol 0, so `2.0` is 2, `2.5` 2, `left` 0): a `dac~` inlet whose channel is below 1 writes nothing and an
  `adc~` outlet whose channel is below 1 is zero, as Pd skips a channel outside the device's (`dac_dsp`,
  `adc_dsp`); a `dac~` channel above 2 stays a hard error (pdlang renders stereo), and so does an `adc~`
  channel above 64 or its multichannel `-m` form. Three or more adds into one channel run in Pd's order:
  the `dac~`s in Pd's DSP chain order (`lower::delay::pd_dsp_order`), each one's inlets in inlet order;
  a patch whose chain order pdlang does not model is refused (`tests/cases/pdio.mk`).
- **`sig~` messages.** hvcc: `libs/pd/sig~.pd` (`@hv_obj var $1`), `HLangVar.py:41-52` (a control inlet
  connection → `__var~f` + `__varread~f`), `HvSignalVar.c:41-45` (`sVarf_onMessage`: a float element 0 sets
  the value; bang / symbols ignored; a second element only matters for SIMD builds), `:31-32`
  (HV_SIMD_NONE `o->v = k`), init `sVarf_init(o, k, 0, false)`. pdlang: `CtlOp::SigSet`, one f32 cell
  (init = the creation arg), read each sample after the due dispatches.
- **`osc~` messages.** hvcc: `libs/pd/osc~.pd` (inlet 0 `-~>` → `@hv_obj phasor $1` inlet 0, inlet `phase`
  → its inlet 1; with no signal on inlet 0 it is `__phasor_k~f`), `HvSignalPhasor.c:60-79`
  (`step.s = (hv_int32_t)(f * (2^32 / sr))`, f32 × double), `:117-141` (phase: wrap in float to [0, 1],
  `(hv_uint32_t)(p * 2^32)`). So an osc~ message is exactly the control `phasor~` op of section 8
  (`CtlOp::PhasorFreq` / `PhasorPhase`) on the osc~'s phase slot, and its output is the unchanged osc~
  kernel with the increment read from a mutable cell. Hard errors: a SIGNAL into either osc~ inlet, any other incoming edge on a non-schedule osc~, a message into
  sig~ inlet ≥ 1 / osc~ inlet ≥ 2, a message-driven sig~ with a non-numeric / multi creation arg (and then an
  osc~ phase that wraps to exactly 1.0, C UB, which hvcc mode lowers as phase 0: docs/HVCC-SCOPE.md "Phase messages").
- **Measured:** 5 dac~ probes + 7 sig~/osc~ probes × 48000/480/100, 44100/37/300, 48000/1/3000,
  96000/64/500, ctx partition 1,7,64,480,13: 48/48 rows inf / 0 differing (native render + ctx vs native
  hvcc, wasm render + ctx vs emcc), fma == hvcc, 0 fast-math, ARM link OK, 0 `.f64`; 2 `dac~ 1` mono
  probes × 4 geometries `VERBATIM EXACT` (R all +0.0). Mutants: dac~ args ignored fails 5 probes (20
  rows); osc~ frequency message dropped fails 5 probes (20 rows).
- **Unchanged / still open:** a signal-rate osc~ or sig~ input, runtime messages, more than 2 output
  channels. Not fixed: a constant `osc~` arg that is not exactly representable in
  f32 (e.g. `osc~ 440.1`) uses the f64 arg for its increment while hvcc uses the `440.1f` literal —
  90.85 dB, 47 723 / 96 000 differing samples; a
  message-driven osc~ starts from the same arg increment, so the same applies to its initial frequency.

## 10. Self-connections

A control object whose outlet is connected to one of its own inlets (`[+ 1]`'s outlet 0 into its inlet 1, an `[f]`
into its right inlet, `list split`'s middle outlet into its left inlet).

- **hvcc mode** refuses it, `is connected to its own inlet (outlet <o> -> inlet <i>): hvcc fails at generation on
  a control self-connection, so it is not supported` (rule code `bad-connection`): hvcc's generator fails on it
  (hv2ir `HeavyLangObject.py` `replace_connection`, `ValueError ... is not in list`). The text is raised at three
  sites: the static schedule's edge check (`plan.rs` `bmc_classify_edge`; a `del` / `delay` feeding itself keeps its
  self-retrigger refusal), the value-object expansion (`desugar.rs` `expand_values`) and the queue's library
  expansion (`queue_libs.rs`), the last two through `desugar.rs` `self_connection_check`.
- **libpd and pdlang mode** take it as Pd does. Pd appends each connection to the end of its outlet's list
  (src/m_obj.c:694-702 at f009fd8d, `obj_connect`), so an outlet sends along the self-connection in the order the
  connections were made (file order), like any other connection: a message into a cold inlet only stores, and one
  into the hot inlet runs the object again, nested. The static schedule's simulation and the run-time queue follow
  the edge as they follow any other. An expanded object (a value object, a library on the queue) has the edge
  rewired to the inner nodes its inlet feeds, in the template's order (`desugar.rs` `self_inlet_targets`); an inlet
  its template passes straight to an outlet keeps a pd-mode refusal of that wording (`bad-connection`).
- **A hot-inlet loop that never ends** (`[+ 1]`'s outlet into its own left inlet): Pd follows it to its limit on
  nested outlet calls (`STACKITER`, 1000, src/m_obj.c:359), posts `stack overflow` (`outlet_stackerror`,
  src/m_obj.c:570) and drops the messages until the stack unwinds (src/m_obj.c:367-380). The static schedule
  refuses it as any message loop (`control message recursion (a message loop) is not supported`, `message-loop`);
  the run-time queue builds it, but its build of that shape does not yet stop at the limit.
- **Measured:** `tests/cases/selfconn.mk` (the static schedule: `+` / `*` / `f` / `int` into the right inlet, the
  self-connection before or after a path that re-enters the hot inlet, a `change` that sends itself its own
  output; the queue: `+` / `*` / `f` and `list split`'s middle outlet into its left inlet), each row exact and
  trace vs libpd in both pd modes.
