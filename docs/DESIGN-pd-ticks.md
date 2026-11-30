# DESIGN — Pd's 64-sample message tick and `line~`'s block ramp in libpd mode (cycle 104, w3-ticks, B105 step 3; G6)

Status: section 6 step 1 (the static schedule) is implemented (cycle 105, w2-ticks1; "Step 1 as built" at the end),
step 2 (the run-time queue) too (cycle 106, w1-qticks; "Step 2 as built"), and step 3 (`line~` rule L, cycle 107,
w1-linel; "Step 3 as built"); steps 4-5 are design only. libpd mode is `-fcompat=libpd` (PLAN D110; the default `-fcompat=hvcc` keeps today's
output byte for byte). Evidence: `35ea9b65:harness/evidence/pdticks-cycle104/` (`RESULTS.md` has the commands, the full table and the
unknowns). Pd source: Pd 0.56-5, pure-data `f009fd8d` (the pin in `docs/TOOLCHAIN.md`); `file:line` below is in its `src/`.
Background: `docs/RESEARCH-pd-vs-hvcc-kernels.md`, section "line~ (A) and message timing (A)".

## 1. The measured rule

Four rules, all measured on libpd renders against hvcc and pdlang (33 probe renders, 22 probes, host blocks 480 / 64 / 37,
8 / 16 / 32 / 44.1 / 48 kHz). `check_rule.py` checks every step, ramp and oscillator row against rules T + X in Pd's own
arithmetic: 292 Pd change samples, all match.

- **T (tick).** A control message takes effect at the start of the 64-sample tick that holds its logical time, counted from
  time 0; the host block size plays no part. Exactly: with Pd time `s` (rule X), the message runs in tick k with `A_k <= s <
  A_(k+1)` and takes effect at sample `64 · k`, where `A_k` is Pd's tick end accumulated as `A_(k+1) = A_k + TPT`, `TPT =
  (double)((float)64 / (float)sr) · 14112000`. Source: `m_sched.c:365-390` (`sched_tick` runs every clock with `c_settime <
  next_sys_time`, the END of the tick about to be computed, then `dsp_tick()`), `m_sched.c:21-24` (`SYSTIMEPERTICK`: `int /
  t_float`, so `64/sr` is rounded to f32), `m_class.c:74` (`pd_systime = 0`). Away from a tick boundary this is `floor(t /
  64) · 64` with `t = ms · sr / 1000` real-valued. ON a boundary the f32 tick length decides: it is short at 44.1 / 48 kHz
  and the other rates of the 44.1 / 48 families, so the message stays (t17: 768 at 48 kHz), and long at 8 / 16 / 32 kHz, so
  the message runs one tick early (t22: 448 / 192 / 64 instead of 512 / 256 / 128). `tpt.txt` lists TPT per rate.
- **X (exact time).** Logical time is real-valued: `clock_delay` sets `settime = systime + 14112 · ms` in double
  (`m_sched.c:113-119`; `TIMEUNITPERMSEC = 32 · 441` per ms, `:21`), a clock fires with `systime = settime` (`:373`), so
  re-arming (`metro`, `x_time.c:159-164`, `x_deltime` is `double`, `:148`) never truncates. hvcc truncates every delay to
  `(hv_uint32_t)(ms · sr / 1000)` samples and accumulates the truncated counts. Rounding hvcc's truncated timestamps to the
  grid is NOT enough: on `metro 7.01` it gets 83 of 213 Pd changes right (`naive_rule.txt`).
- **O (order).** Messages run in exact-time order, ties in the order they were set (`clock_set`, `m_sched.c:88-111`). Two
  messages that hvcc stamps with the same truncated sample run FIFO in hvcc but in time order in Pd (t21: final value 1 in
  Pd, 2 in hvcc). All messages of a tick run before its first sample, so a cell written twice in one tick shows only the last
  value (t06, t21).
- **L (`line~`).** `d_ctl.c:92-124, 164-184, 193`: a ramp of `ms` starts at the tick where its message runs (rule T) and lasts
  `nticks = max(1, (int)(ms · sr / (1000 · 64)))` whole ticks (f32 arithmetic: `x_inletwas · x_dspticktomsec`). Per tick,
  `f = value; out = f; f += inc` for 64 samples with `inc = (1/64) · biginc`, then `value += biginc`, `biginc = (target -
  value) / nticks` computed at the ramp's first tick; when no tick is left the output is `target`. hvcc: per-sample slope over
  the truncated sample count.

| Path | Source | Rows (host blocks) | Due (exact) | Pd | hvcc = pdlang today |
|---|---|---|---|---|---|
| `sig~` | `del 10` @48k | t01 (480, 64, 37) | 480 | 448 | 480 |
| `sig~` | `del 10` @44.1k | t01 (480) | 441 | 384 | 441 |
| `sig~` | `del 1` | t02 (480, 37) | 48 | 0 | 48 |
| `sig~` | `del 10.3` | t03 (480, 37) | 494.4 | 448 | 494 |
| `sig~` | `del 16` (on the grid) @48k | t17 (480, 37) | 768 | 768 | 768 |
| `sig~` | `del 16` (on the grid) @32k / 16k / 8k | t22 (480) | 512 / 256 / 128 | 448 / 192 / 64 | 512 / 256 / 128 |
| `sig~` | `pipe 10` | t05 (480) | 480 | 448 | 480 |
| `sig~` | `metro 7` | t04 (480, 37) | 336 k | floor(336k/64)·64 (28/28) | 336 k |
| `sig~` | `metro 7.01` | t20 (480) | 336.48 k | floor(336.48k/64)·64 (213/213) | 336 k |
| `sig~`, 2 msgs | `del 10`, `del 10.4` | t06 (480) | 480, 499.2 | 448 (last value only) | 480, 499 |
| `sig~`, 2 msgs | `del 10.31`, `del 10.30` | t21 (480) | 494.88, 494.4 | 448, time order | 494, FIFO order |
| `phasor~` freq | `del 10` | t12 (480) | 480 | 448 | 480 |
| `osc~` freq | `del 10` | t13 (480) | 480 | 448 | 480 (pdlang refuses) |
| `*~` right float | `del 10` | t14 (480, 37) | 480 | 448 | 480 |
| `delread~` time | `del 10` | t15 (480) | 480 | 448 | 480 (pdlang refuses) |
| `line~` 100 ms @48k | `del 10` | t07 (480, 37) | 480 | 448, 4800 samples (75 ticks) | 480, 4800 |
| `line~` 100 ms @44.1k | `del 10` | t08 (480) | 441 | 384, 4352 (68 ticks) | 441, 4410 |
| `line~` 10 ms | `loadbang` | t09 (480) | 0 | 0, 448 (7 ticks) | 0, 480 |
| `line~` 10.5 ms | `del 10` | t16 (480) | 480 | 448, 448 (7 ticks) | 480, 504 |
| `line~` jump | `del 10` | t18 (480) | 480 | 448 | 480 |
| `vline~` | `del 10` / own delay | t10, t11, t19 | 480 / 480 / 441 | 480 / 480 / 441 (sub-sample, NOT on the grid) | refused by both |

## 2. Where pdlang decides a message's effect time today

| Path | Plan / compile time | Init (sr known) | Run-time delivery |
|---|---|---|---|
| (1) static loadbang schedule (cycle 35: `del` / `pipe` -> `sig~`, `line~`, binop vars, phasor) | `control/plan.rs` (event table, `ms2samples` reference `:1227`) | `lower/rt.rs` `build_ctl_rt` `:1274`, `ms2samples_ir` `:345` (calls `:1398` ramp lengths `ctlk`, `:1459` delays `ctld`) into `ctl_sts` / `ctl_ord` | `lower/abi.rs` `emit_block_loop` `:330-360`: per sample, events with `ctl_sts[e] <= now` (`ev.due`) |
| (2) timed static class (cycle 45: prints, `timer`, `snapshot~`) | `control/timed.rs` `ts_eval` `:515`, `decide_le` `:1058` (order of two timestamp sums for every sr >= 8 kHz) | `lower/rt.rs` `build_timed_init` `:579` (`:649`) | `lower/rt.rs` `emit_timed_delivery` `:931`; `emit_deferred_delivery` `:1132` (block start) |
| (3) run-time queue (cycle 46+: `metro`, control `line`, re-arming delays, queue -> signal cells) | `control/build_queue.rs` `build_queue` `:395`; models `control/qsim.rs`, `QMachine` in `control.rs` | `lower/queue_init.rs` `build_queue_init` `:235` (`:269`, `:276` init delays) | `lower/queue_gen.rs` `QStmt::Sched` `:674` (node ts = own ts + samples), `ms_samples` `:1081` (run-time ms); `lower/queue_init.rs` `emit_queue_delivery` `:1134` (`qmin <= now`) |
| (4) host parameters / MIDI in | `control/params.rs` | | the host's call: on the queue or the ctl table at the host block |
| `line~` kernel | `control/sim.rs` `:1330` (model) | ops `lower/rt.rs` `CtlOp::LineRamp` `:1392`, `RtOp::Ramp` `:420`; queue `QStmt::LineSet` `queue_gen.rs:996`, `LineStop` `:1040` | `lower/abi.rs` `:380-400` (`__hv_line_f`: `out = n<0 ? t : x; n -= 1; x += m`) |

Every path stamps an event with an integer sample (hvcc's truncated count) and delivers it at that sample. `now`
(`ctl_now`, `abi.rs:145`, `:452`) counts samples from 0 across host calls, so the grid of rule T is already available and is
host-block independent (pdlang's hvcc-mode renders at 480 / 64 / 37 are identical, `ticks.log`).

## 3. The libpd-mode design

**One idea: copy Pd's scheduler arithmetic, delivered at tick starts.** In libpd mode an event carries its Pd time `s` (f64,
Pd units, 14112 per ms; `s = parent s + 14112 · (f64) ms` with `ms` the f32 argument, rule X), and the ctx carries Pd's tick
end `A` (f64) and `TPT` (f64, computed in `pdlang_init` exactly as `m_sched.c:23-24`). At every sample n with `n & 63 == 0`
(a tick start; `now` already counts samples from 0 across host calls) the code does `A += TPT` and then dispatches every
pending event with `s < A`, in `(s, set order)`, re-checking after each body so an event scheduled inside the tick also runs
(Pd's `sched_tick` loop). At other samples nothing is delivered. This replaces the per-sample `key <= now` check in libpd mode.

Why not an integer key per event (`E = 64 · floor(s / TPT)`, corrected against `k · TPT`, and keep `key <= now`): it needs no
per-tick work, but `k · TPT` differs from Pd's accumulated `A_k` after 10998-28534 ticks (`tpt.txt`), so a message within a
few ULPs of a boundary could land one tick off. The accumulator costs one f64 add and compare per 64 samples and is exact. If
the Curator prefers the integer key, it is a drop-in: only the delivery comparison changes.

Per path:

1. **Static schedule (path 1)**. `s` does not depend on sr (it is a sum of `14112 · ms` terms in firing order), so the plan
   computes every event's `s` at compile time and sorts the table by `(s, set order)` instead of hvcc's `(truncated ts,
   FIFO)`; the order is then a plain comparison of known f64 values, true for every sr. `ctl_sts` holds `s` (f64 constants;
   they can live outside the ctx). Delivery in `emit_block_loop` (`abi.rs:330-360`): at a tick start, `while ev < nd &&
   sts[ev] < A`. `build_ctl_rt` no longer calls `ms2samples_ir` for delays in libpd mode.
2. **Run-time queue (path 3)**. A node's timestamp becomes `s` (f64). `QStmt::Sched` computes the child's `s = node s +
   14112 · (f64) ms`, with `ms` the run-time f32 from `ms_samples`'s input (`queue_gen.rs:1081`, no truncation); insertion
   orders by `(s, insertion)`. `emit_queue_delivery` runs at tick starts with `qmin < A`; it already re-reads `qmin` after each
   pop. `metro` re-arms from the node's own `s` (rule X, t20). State: +4 bytes per node (u32 -> f64; N = 8·D + 1 + F nodes).
3. **Timed class (path 2)**. Events that write a signal-visible cell (a `snapshot~` read time, a `timer` value) take the
   static path's rule. A `print`'s reported timestamp has no Pd equivalent (Pd prints carry no sample time): keep hvcc's value
   in libpd mode until the Curator decides otherwise (open question 1).
4. **Host parameters, MIDI, deferred `list store` sends (paths 2 deferred, 4)** — unchanged in libpd mode for now: where Pd
   applies a host message is not measured (section 5).
5. **`line~` (rule L)** — libpd-mode ramp ops and a libpd-mode kernel, a copy of `d_ctl.c`. The message ops (static
   `CtlOp::LineRamp` / `LineJump` / `LineStop`, queue `QStmt::LineSet` / `LineStop`) do what `line_tilde_float` /
   `line_tilde_stop` do (`:164-184`): a ramp sets `target` and `inletwas = ms` (`inletwas > 0` is the `x_retarget` flag); a
   jump sets `value = target`, `ticksleft = 0`, `inletwas = 0`; `stop` sets `target = value`, `ticksleft = 0`, `inletwas = 0`.
   The kernel at sample n, at a tick start (`n & 63 == 0`), does `line_tilde_perform`'s prologue (`:97-108`): flush a denormal
   `value` (`PD_BIGORSMALL`), and if `inletwas > 0`: `nticks = max(1, (int)(f32 inletwas · f32 (sr / 64000)))`, `ticksleft =
   nticks`, `biginc = (target - value) / nticks`, `inc = f32(1/64) · biginc`, `inletwas = 0`; then `f = value` if `ticksleft
   > 0`, else `value = target`. Every sample outputs `f` (or `target`) and does `f += inc`; at the tick's last sample
   `value += biginc`, `ticksleft -= 1` (`:109-115`). Keeping the retarget in the kernel, as Pd does, makes several messages in
   one tick and the denormal flush come out in Pd's order. Cells: hvcc's four (n, x, m, t) become ticksleft, value, inc,
   target, plus three f32 (`biginc`, the running `f`, `inletwas`). The kernel needs `now`, which the block loop has.

**Interactions.**
- **`vline~`** keeps Pd's sub-sample time (t10, t11, t19: not on the grid, `d_ctl.c:254-263`). pdlang and hvcc refuse
  `vline~`; if it is ever lowered, it must place a segment at its sub-sample time inside the block (`s` relative to the
  tick), not at the tick start.
- **A host block that is not a multiple of 64** (37 measured): tick starts are found from the global `now`, so a tick start
  in the middle of a host block is handled by the existing per-sample loop.
- **Messages in the same tick**: all run at its first sample in `(s, set order)`; the cells show the last value (t06, t21);
  `line~` takes the last ramp from the same block-border value.
- **The timed proofs and their 8 kHz sample-rate floor** (PLAN D104, last sentence; `decide_le`): in libpd mode, the ORDER of
  two events is a comparison of `s` values, which do not depend on sr, so no ordering proof needs the floor. Which events
  share a tick depends on sr, but that is decided at run time by `A` and needs no proof. The `__delay` 8-slot bound and the
  static-table exactness conditions are hvcc lowering conditions; keep them unchanged in libpd mode (Pd has no slot limit, so a
  patch inside the bound behaves the same; a patch outside it stays refused).
- **Wrap**: hvcc mode refuses timestamps >= 2^32 samples (about 24.9 h at 48 kHz). In libpd mode `s` and `A` are f64, as in
  Pd; keep the same limit on `now` so both modes refuse alike.
- **`delread~` min delay, `phasor~` / `osc~` kernels**: separate B105 kernel items (research doc), not timing.

**State, against the expected "none".** It is not none, but it is small and libpd-mode only: two f64 in the ctx (`A`, `TPT`),
each queue node's timestamp widened from u32 to f64, the static table's timestamps as f64 constants, and three more f32
cells per `line~` (rule L). The hvcc-mode layout and `docs/STATE-ABI.md` are unchanged; the libpd-mode layout needs its own
STATE-ABI section.

## 4. Tests that would prove it

- **Unit (no render)**: pure Rust reference functions `pd_tpt(sr) -> f64`, `pd_time(ms_terms) -> f64` and `pd_effect(s, sr)
  -> u32` (accumulating `A` as Pd does; `check_rule.py`'s `tpt` / `pd_effect` are the model), with the table of section 1 as
  cases (t01 448 / 384, t02 0, t03 448, t17 768, t22 448 / 192 / 64, t04 / t20 every bang), and `pd_tpt` against `tpt.txt`
  for the twelve listed rates. A libpd-mode `line~` model (`nticks`, the per-tick values) against
  `harness/testdata/pdkernels-cycle103/line_model.c`'s dump.
- **Renders**: `harness/pdref.py --rows 35ea9b65:harness/evidence/pdticks-cycle104/rows.txt --pdlang-arg -fcompat=libpd` (w2-pdref2 adds
  `--pdlang-arg` this cycle): snr(pd, pdlang) = inf on t01-t05, t12, t14, t17, t18, t20-t22 at every geometry; t07-t09, t16
  and hvcc's `test-line.pd` at 44.1 / 48 kHz (`k_line48`) inf or above 90 dB. `check_rule.py`'s pd prediction applied to the
  pdlang column instead of hvcc's.
- **hvcc mode unchanged**: `--compare-bin` over corpus, corpus-negative and corpus-errors with the default compat: 0
  differing objects; the full gate green.

## 5. Unknowns (C6)

Not measured: where Pd applies a host message (`@hv_param`, `@owl`, MIDI in; `pd_render_driver.c` sends none), signal ->
control timing in Pd (`snapshot~`, `env~`, `threshold~`), the deferred `list store` send, `del` / `metro` with `tempo` /
`samps` units (`clock_setunit`, `m_sched.c:124`), several pending `pipe` lists, control `line`, `timer` (Pd reports exact
elapsed ms), `del` chains, a boundary case at 11.025 / 22.05 / 88.2 / 96 / 176.4 / 192 kHz or a non-standard rate (only
`tpt.txt`'s arithmetic, no render), renders long enough to see the accumulated drift of `A` (derived: 1 sample per
9.3·10^7 at 48 kHz, `RESULTS.md`), `line~` inside `block~` (`x_dspticktomsec` uses the canvas block
`n`, `d_ctl.c:193`; pdlang does not lower `block~`), and each `line~` sample value (only ramp starts and ends are checked
here; the cycle-103 model covers the values at 44.1 kHz).

Open questions for the Curator: (1) what a `print` reports in libpd mode (kept as hvcc); (2) whether libpd mode should refuse the
paths whose Pd timing is unknown (host parameters) or keep hvcc's timing there with a note.

## 6. Steps (one Worker session each)

1. **DONE (cycle 105).** **Static schedule, rules T + X + O** (path 1): `A` / `TPT` in the ctx and the tick-start delivery under `-fcompat=libpd`;
   compile-time `s` per event, the table sorted by `(s, set order)`; the unit tests above; renders t01-t03, t05, t12, t14,
   t17, t21, t22 at their geometries, inf vs pd. `--compare-bin` hvcc mode 0 differing.
2. **DONE (cycle 106).** **Run-time queue, rules T + X + O** (path 3): the f64 node time, `(s, insertion)` order, `s` from `QStmt::Sched` without
   truncation, the tick-start `emit_queue_delivery`; the pd variant of `QSim` / `QMachine` for the existing queue tests;
   renders t04, t06, t20 (and a `metro` at bs 37), inf vs pd.
3. **DONE (cycle 107).** **`line~` rule L** on both paths: the pd ramp ops, the three cells, the kernel; renders t07-t09, t16, t18, `k_line48` and
   hvcc's `test-line.pd` at 44.1 kHz.
4. **Research**: extend the pd driver to send host messages at chosen samples (an `harness/` change), measure host
   parameters and signal -> control timing in Pd, then decide paths 2 and 4.
5. **Report**: the pdref corpus sweep with `--pdlang-arg -fcompat=libpd`, before / after steps 1-3.

## Step 1 as built (cycle 105, w2-ticks1)

Evidence: `35ea9b65:harness/evidence/pdticks-cycle105/RESULTS.md`. What changed:

- `control/plan.rs`: the reference functions `pd_tpt(sr)`, `pd_time(parent, ms)`, `pd_effect(s, sr)` (section 4's
  unit model; `pd_tpt` equals Pd's own value bit for bit at the twelve rates of `tpt.c`) and `pd_order`, the
  `(s, set order)` selection (the same as `order_at` with hvcc's truncated sample replaced by `s`). Under
  `-fcompat=libpd`, a static-schedule plan with at least one dispatch and no timed part carries
  `ControlPlan::pd_ticks` (per rank: `s` and the dispatch index); every other plan, and hvcc mode, has `None`.
- `lower/rt.rs` `build_ctl_rt`: with `pd_ticks`, the table is two private constants (`ctl_pd_sts` f64,
  `ctl_pd_ord` i32) instead of the `ctl_sts` / `ctl_ord` state and the init-time `ms2samples` + O(D^2) selection;
  the state holds `A` (0) and `TPT` (f64, `align 4`). The ramp lengths and phasor increments of the ops keep their
  hvcc init arithmetic (rule L is step 3).
- `lower/abi.rs` `emit_block_loop`: with `pd_ticks`, a tick-start block (`now & 63 == 0`: `A += TPT`) precedes the
  dispatch loop, whose test is `s < A`; at other samples the loop is skipped. The loop re-tests after each body, so a
  dispatch whose `s` falls in the same tick (a `del 0` set by an earlier one) runs in that tick.
- `docs/STATE-ABI.md` section "libpd mode".

Corrections to sections 2 and 6: `pipe` is not on the static schedule. A `pipe` -> `sig~` patch (t05) lowers on the
run-time queue (path 3; `pipe` is a static-schedule relay only on the timed path), so t05 keeps hvcc's timing until
step 2. Of the step-1 render list, t05 is the one row this step does not move (31.72 dB vs Pd, as hvcc).

## Step 2 as built (cycle 106, w1-qticks)

Evidence: `35ea9b65:harness/evidence/pdqticks-cycle106/RESULTS.md`. Section 6 step 2 is DONE. What changed:

- `control/queue.rs`: `QueuePlan::pd` (set by `build_queue` from `patch.compat`). The reference machine `QMachine` has a
  pd variant: per node its Pd time `s`, per delay its ms (`pd_ms`: `max(ms, 0)`, NaN -> 0), `pmin`, Pd's `A` and `TPT`
  (`pd_tpt`) and `cur`, the Pd time of the node being dispatched. `before_sample` does nothing unless `now & 63 == 0`;
  then `A += TPT` and it pops the least `(s, insertion)` node while `s < A`, re-scanning after each body. A `Sched`
  sets its child at `pd_time(cur, ms)` (rule X: `metro` and every re-arm count from the node's own exact time; a flush
  keeps the flusher's `cur`). A body's ts is the delivery sample `now`, so a print's ts and `system currentTime` are the
  sample the message runs at. `run_cell` traces one cell per sample for the tests (`control/pdqticks_cycle106_tests.rs`).
- `lower/queue_init.rs`, `queue_gen.rs`: the 4r block in libpd mode (`docs/STATE-ABI.md`, "the run-time queue on Pd's
  64-sample tick"): an f64 `s` per node in place of the u32 ts, f32 ms in the delay and constant-ms words, and eight
  words at the end (`pmin`, `cur`, `A`, `TPT`). `pdlang_q_run` has a pd form (`build_queue_run_pd`); `QStmt::Sched`
  computes `cur + 14112 * (double) ms` from the delay's f32 ms; `SetMs` stores the clamped f32 ms; `SetSamples` (hvcc's
  `__delay` inlet 2, no vanilla object reaches it) stores `(float)(max(0, v) * 1000 / sr)`.
- **A / TPT are the queue's own pair**, computed with the static schedule's arithmetic (`rt.rs` `build_ctl_rt`; same
  f32 tick, same f64 product). A plan is either a static schedule or a queue (`ControlPlan::build` returns the queue
  plan with `..ControlPlan::default()`, so `pd_ticks` and `queue` never coexist), so the two pairs never run in one
  module. Unifying them into one ctx pair is a follow-up only if a plan ever holds both.
- `lower/abi.rs`: `QueueRt::pd`; `emit_queue_delivery` in libpd mode is the tick block (`q.ptick`: `A += TPT`, call
  `pdlang_q_run` when `pmin < A`) instead of the per-sample `q_min <= now`.
- **Messages not set by a delay** take Pd's current time `A` (the last tick end): a host message from
  `pdlang_send_message` (`A + 14112 * ms` with a delay; where Pd applies host messages is still not measured, section 5)
  and an `env~` / `snapshot~` message, which Pd sets with a 0-delay clock during `dsp_tick`, when `pd_systime` is already
  the tick end (`m_sched.c:389`). Neither is rendered against Pd this cycle (C6).

Limits (C6): the compile-time pending bounds (`QDelay::bound`, the 8 slots, the node capacity) are hvcc's, proven on
hvcc's timing; libpd mode delivers at most 63 samples later, and no proof covers its pending counts (the IR skips a
`Sched` that finds no free slot; the reference machine panics). Control `line` and the queue's `line~` keep hvcc's ramp
arithmetic (rule L, step 3; control `line` is Pd's since cycle 137, below). A plan with a timed part kept hvcc timing
until cycle 146 (below, "The timed plan on the tick").

## Step 3 as built (cycle 107, w1-linel)

Evidence: `35ea9b65:harness/evidence/pdline-cycle107/RESULTS.md`. Section 6 step 3 is DONE. What changed:

- `control/pdline.rs`: the reference model `PdLine` (seven cells: ticksleft, value, inc, target, biginc, f, retarget),
  `pd_line_nticks(ms, sr)` (`(int)((float) ms * ((float) sr / 64000))`, at least 1), `pd_line_is_ramp` (`ms > 0`) and
  `pd_bigorsmall` (`m_pd.h:940-945`). `PdLine::sample(now)` is the kernel one sample at a time. Unit tests
  (`lower/pdline_cycle107_tests.rs`) check it bit for bit against a C copy of `d_ctl.c`
  (`35ea9b65:harness/evidence/pdline-cycle107/pdline_model.c`, ten scripted cases: 100 ms at 48 / 44.1 kHz, 10.5 ms, two ramps
  in one tick, a jump, a stop mid-ramp, a denormal start value, a ramp to a tiny target, 1 ms at 32 kHz, retargets
  every 7 ms) and against cycle 103's `line_model.c`.
- **`retarget` carries nticks.** Pd sets `x_retarget = 1` and `x_inletwas = ms` in the message and computes nticks in the
  perform routine from `x_inletwas * x_dspticktomsec`. Only the message writes `x_inletwas` and `x_dspticktomsec` is
  fixed for a run, so the message computes nticks and stores it in `retarget` (0 = no ramp pending); the kernel's
  tick start does the rest (denormal flush, `biginc`, `inc`) in Pd's order. One i32 cell replaces Pd's flag plus float.
- **Static schedule** (`lower/rt.rs`): with `ControlPlan::pd_ticks`, every `line~` gets the three more cells
  (`line_pd`); `CtlOp::LineRamp` with `ms > 0` becomes `RtOp::Ramp` whose `ctl_k` constant is nticks
  (`pd_nticks_ir`, computed by init), with `ms <= 0` a jump; `Jump` / `Stop` follow `line_tilde_float` /
  `line_tilde_stop`. `pd_ticks` is now `Some` on a libpd-mode plan with no dispatch too (a loadbang-only `line~`, t09); with no
  dispatch there is still no table and no A / TPT.
- **Run-time queue** (`lower/queue_gen.rs`, `control/build_queue.rs`, `control/queue.rs`): a libpd-mode queue `line~`
  has seven cell words (`line_words(true)`); `QStmt::LineSet` / `LineStop` have pd forms (nticks from the run-time ms
  and 4r's `sr64`); `QMachine` runs `PdLine::msg` / `stop` on the same words.
- **Kernel** (`rt.rs` `emit_pd_line_sample`, called from `lower/abi.rs` for both paths): straight-line selects keyed on
  `now & 63` (0: the perform prologue; 63: `value += biginc`, `ticksleft -= 1`). It needs only `now`, so a host block
  that is not a multiple of 64 renders the same samples (t07 at block 37, p1 at 37).

Measured (`libpd` mode vs the libpd library, `rows.after.txt`): t07-t09, t16, t18, `k_line48`, `test-line.pd` at 44.1 and 48 kHz,
`q2_env_osc_stop` (queue path, was 38.19 dB) and both fresh probes (a queue `metro 7` retargeting `line~`, a 1 ms ramp
at 32 kHz) are inf at every geometry. Whole corpus in libpd mode: 0 errors, 17 renders closer to Pd, none further
(`cmp_corpus.txt`). hvcc mode: `irdiff.txt`.

Limits (C6): a NaN ms is a jump here (Pd ramps with `(int) NaN` ticks, undefined in C); an ms whose nticks exceeds
2^31 saturates (`fptosi.sat`) where x86 Pd gets INT_MIN. A `line~` in a libpd-mode plan with a timed part keeps hvcc's
ramp, like the rest of that plan. A message delivered between tick starts (host messages, path 4; not measured in Pd)
acts at once on the cells: a jump or stop shows from the next sample, a ramp waits for the next tick start. Control `line`
(the message object) is unchanged here (cycle 137 made it Pd's: "Control `line` as built" below). A float into `line~`'s right inlet alone is handled as hvcc's queue handles it
(`qsim.rs`: `sLine_onMessage` ignores the inlet), not as Pd's `x_inletvalue`; whether a corpus row sends one was not
checked.

## `pipe` bang as built (cycle 108, w2-pipebang, B105 (n))

Evidence: `35ea9b65:harness/evidence/pdpipe-cycle108/RESULTS.md`. Pd 0.56-5 (pure-data `f009fd8d`), `src/x_time.c`:

- **Slots.** `pipe_new` (`:437-515`): the last creation arg is the delay (`:446-458`, a non-float is an error and 0);
  every arg before it is one typed slot with its own outlet (a float, or `s` / `p` / `f` for symbol / pointer / float
  slots initialised to `symbol` / an empty pointer / 0, `:476-509`), slot i > 0 with its own inlet. No slot args:
  one float slot holding 0 (`:459-464`). The rightmost inlet is a float inlet for the delay (`:511`).
- **Bang.** `pipe` has only a list method (`pipe_setup`, `:646`), so a bang is `pipe_list` with no atoms
  (`pd_defaultbang`, `m_class.c:303-308`): nothing is stored and a copy of EVERY slot's stored value is scheduled at
  the current delay (`:597-615`). `pipe 1 2 5` answers a bang with the stored 1 and 2 (or whatever later lists or
  the slot inlets stored), sent right to left (`hang_tick`, `:529-559`). A symbol slot sends its stored symbol.
- **Float / list / symbol.** A float or a symbol arrives as a one-atom list (`pd_defaultfloat` / `pd_defaultsymbol`,
  `m_class.c:338-366`). `pipe_list` (`:563-616`): an atom past the slots sets the delay first (`:573-578`), then
  atom i is stored in slot i converted to the slot's type (`:580-598`, `atom_getfloat`: a symbol into a float slot stores 0,
  `m_atom.c:13-17`), then the whole slot vector is scheduled. Any other selector has no method (an error, nothing
  scheduled, `m_class.c:298-301`).
- **flush / clear.** `pipe_flush` (`:618-621`) ticks the head of the hang list until it is empty; `pipe_list` pushes
  at the head (`:611-612`), so the NEWEST message goes first (hvcc's `__delay` walks its slots). `clear` (`:623-631`)
  frees every pending message.
- **Delay inlet.** A float sets `x_deltime`; a bang, a symbol or a list of two or more atoms is `inlet_wrong`
  (`m_obj.c:84-88`, `:1006-1009`): an error and no change (hvcc takes a list's element 0). A negative or NaN delay
  is 0 (`x_deltime >= 0 ? x_deltime : 0`, `:615`).

What changed (libpd mode only; hvcc mode is the same IR as master):

- **Run-time queue** (`control/qsim.rs` `pd_pipe_msg`, `control/build_queue.rs`): a user `pipe`'s `__delay`
  (`QSim::pd_pipe`) keeps its one float slot in a state cell of the `__delay` node (init 0). Inlet 0: a bang loads
  the cell and schedules it as a float; a float or an all-float list stores atom 0 (atom 1 first is a `SetMs`) and
  schedules it; `flush` / `clear` as before. Inlet 1: a lone float is a `SetMs`, anything else nothing. No new IR:
  `Let` / `Load` / `Store` / `Sched` are the existing statements. makenote.pd's inner `pipe` (another origin) keeps
  hvcc's `__delay`.
- **Timed path** (`control/timed.rs` `pd_pipe_send`): the same rule on the compile-time queue (the stored float is a
  compile-time value), and `flush` sends the newest first. The timed path kept hvcc's timing in libpd mode (PLAN D110)
until cycle 146 ("The timed plan on the tick").
- **The static schedule** never lowers `pipe` (section "Step 1 as built", corrections), so nothing changes there.
- **Refused in libpd mode**, with a clang-style error naming the `pipe`: any other message into the left inlet (a symbol,
  `list ...` with a symbol, `stop`, ...; `PD_PIPE_MSG_REFUSAL`) and, on the queue, a `flush` of a pipe that may hold
  more than one message (`PD_PIPE_FLUSH_REFUSAL`; slot order and Pd's newest-first order agree only for one).
  A pipe with more than one creation arg (several slots) stays refused in both modes, as before.

Measured: j106h, j106b and the fresh probes p2-p4 are inf vs libpd at 48 and 44.1 kHz, block 64; p1 (a 2-slot
pipe) is refused (`RESULTS.md`).

## `print` time as built (cycle 109, w1-pdprint, B105 (x), rule P)

Evidence: `35ea9b65:harness/evidence/pdprint-cycle109/RESULTS.md`. Pd 0.56-5 (pure-data `f009fd8d`), `src/m_sched.c`:

- **Pd's time while a print runs.** A print has no time stamp; Pd's logical time then (`clock_getlogicaltime`,
  `:147-150`) is `pd_systime`, which `sched_tick` sets to each clock's own `c_settime` before calling it (`:365-390`;
  between ticks and during `dsp_tick` it is the tick end `A`, `:386-389`). So it is the message's exact time `s`:
  `parent + 14112 * (double) ms` for a delay (`clock_delay`, `:113-119`), `A` for a host message (research rule H),
  and the tick end after the crossing for `threshold~` (its 0-delay clock is set during `dsp_tick`, `d_ctl.c:797-840`).
- **The reported sample** (`control::pd_print_ts`): `floor(s * 64 / TPT + 2^-7)`, saturated to u32. Pd computes 64
  samples per `TPT` (`pd_tpt`, the binary32 tick), so `s * 64 / TPT` is the sample index `s` falls on in Pd's audio
  stream. The `2^-7` slack (below the shims' `%.3f` ms rounding, 0.024 samples at 48 kHz) absorbs the f64
  accumulation of `A` and the binary32 tick, so a tick start reports `64 k` and `del 10` 480 at every rate of
  `tpt.c` (unit test). For a delay of a whole number of samples this is hvcc's value; for fractional or accumulating
  delays it is Pd's exact time (`metro 7.7` at 48 kHz: 369, 739, 1108, 1478, 1848, where hvcc sums 369 per tick).

What changed (libpd mode only; hvcc mode emits master's IR):

- **Run-time queue** (`lower/queue_gen.rs` `QGen::print_ts`, `control/queue.rs` `QMachine`): a print's ts is
  `pd_print_ts(cur, TPT)` from the 4r words `cur` (the dispatched node's `s`) and `TPT`. The delivery sample (the tick
  start), `system currentTime` and `pdlang_host_send`'s ts are unchanged.
- **Timed path** (`control/timed.rs`, `lower/rt.rs` `build_timed_init`): every queue node carries its Pd time
  (`pd_time` from its parent's, in delivery order), and `TEvent::pd` keeps it under `-fcompat=libpd` (`None` in hvcc
  mode). Init stores each event's reported sample in the libpd-mode table `tev_pts` (`tdv_pts` for the deferred `list
  store` sends, stamped with the send's own time, since Pd's send is synchronous, `x_list.c:373-397`); the delivery
  test kept hvcc's `ts` (PLAN D110) until cycle 146, which delivers at the tick start ("The timed plan on the tick"). A
  `snapshot~` output's print takes the bang's
  time (Pd answers the bang at once, `d_ctl.c:480-483`). `TimedPlan::trace_at` reports the same.
- **`threshold~`** (`lower/abi.rs`, `ThrPlan::pd` from `patch.compat`): a bang's print reports `(n & ~63) + 64`, the
  end of the crossing's tick, also when held for the next host call.
- **Static schedule**: prints only at the loadbang instant (`sim.rs` refuses a print after a `del`), Pd time 0, ts 0:
  unchanged.

Limits (C6): Pd's printed time is ms-based (`s / 14112`) while the reported sample is tick-based; the two differ by
the binary32 tick's relative error (at most 4.8e-8, `tpt.c` rates), so for a delay of an exact sample count at 32,
16 or 8 kHz (tick longer than nominal) the reported sample is one less once that error exceeds the slack (a delay
of more than about 1.6e5 samples, ~5 s). Nothing measured reaches it. A `timer`'s printed VALUE keeps hvcc's
arithmetic (only the stamp is Pd's). On the timed path the print ORDER is hvcc's delivery order; where hvcc's
truncated sums order two events differently from Pd's exact times, the stamps are Pd's but the order is not
(no corpus row or probe shows it).

## `snapshot~` as built (cycle 113, w2-snapshot, D2)

Evidence: `35ea9b65:harness/evidence/pdsnapshot-cycle113/RESULTS.md`. Pd 0.56-5 (`src/d_ctl.c:430-500`): the perform routine
stores the LAST sample of every tick (`s_vec + n - 1`, `:476`), a bang outputs the stored value at once
(`:480-483`), `set` stores its first atom as a float (none: 0), a float is the main signal inlet's scalar (no output),
any other selector has no method. With rule T, a bang at tick start `64k` returns the sample at `64k - 1` (research
rule S, `docs/RESEARCH-pd-host-timing.md`).

What changed (libpd and pdlang mode, `CompatMode::follows_pd()`; hvcc mode emits master's IR):

- **One value cell per `snapshot~`, written at the tick's last sample.** hvcc's armed read (`__hv_sample_f`: store the
  sample at the message, send it one sample later) is not used. The per-sample code stores the input when `now & 63
  == 63` (queue kernel `pdlang_qsnap<k>`: `ts & 63 == 0`, `ts` = sample + 1) and otherwise keeps the cell. The cell
  starts at 0 (`SETFLOAT(x_vec, 0)`).
- **Run-time queue** (`control/qsim.rs` `pd_snap_msg`, `lower/queue_init.rs` `build_snap_kernel`): a bang is `Let l =
  Load(cell)` and the float leaves the outlet in the same body, depth-first like Pd's synchronous outlet; `set` is a
  `Store`; a float, a list or another selector is no statement. The kernel never queues (the reserved node and the
  snapshot~'s target stay, unused). Delivery is the tick start (step 2), before that sample's signal, so the cell holds
  the previous tick's last sample; a host bang sent mid-tick runs at the next tick start (rule H) and reads the tick
  that just ended.
- **Timed static path** (`control/timed.rs` `pd_snap_msg`, `SigCtl::pd`; `lower/rt.rs` `TAct::SnapSet`,
  `SigCtlRt::pd_snap`; `lower/abi.rs`): no `SnapRead` node and no one-sample term; a bang is one print event per
  receiver at the bang's own time (its print reports Pd's logical time, rule P), `set` is `TAct::SnapSet`. The timed
  path still delivers at hvcc's sample (PLAN D110), which lies in the bang's Pd tick, so the cell holds the previous
  tick's last sample there too.

Measured (`libpd` and `pdlang` mode vs the libpd library, 48 kHz, host blocks 64 / 512 / 32 / 37): h06b, `metro 7`, two snapshot~s in one
tick, host bangs at 1061 / 2112 / 3172, `set 7` before the first bang: inf on every channel; the timed-path print probe
prints Pd's values at Pd's times. hvcc-mode IR = master on 459 rows / 1861 comparisons. pdref (libpd) over the 60
committed probes with a snapshot~: 10 closer to Pd, none further.

Limits (C6): on the timed path, where hvcc's truncated sample and Pd's exact time fall in different ticks the read
would be one tick off (cycle 146: fixed, the timed path delivers at the tick holding Pd's time). The timed path's `set` was not rendered or unit-tested. `vsnapshot~`
is unchanged.

## `;` and `list store` sends as built (cycle 114, w2-sends, D2)

Evidence: `35ea9b65:harness/evidence/pdsends-cycle114/RESULTS.md`; research rule D (`docs/RESEARCH-pd-host-timing.md` section 1).
Pd 0.56-5: a message box's `; recv msg` parts are `binbuf_eval`ed when the box is triggered (`g_text.c:407-409`), the
local part to the outlet first; `list store`'s `send` calls `pd_list` on the receiver at once (`x_list.c:373-397`).
Nothing is deferred, so section 2's path 2 deferral (`emit_deferred_delivery`) and hvcc's `;` wiring (every part from
outlet 0, after every connection of the file; refused on the run-time queue, B39) are hvcc artefacts.

What changed (libpd and pdlang mode only; hvcc mode emits master's IR):

- **A patch rewrite, not a new delivery path.** `control::lower_pd_sends` runs at the end of `desugar_gui`, the last
  front-end rewrite before every path (static schedule, timed, run-time queue). Each `;` part becomes `[msg] -> [s
  recv]`, its edge from the box's own source outlet inserted right after the box's edge (an outlet fires its edges in
  order, as Pd's `obj_connect` appends them), so the local part's chain, then each part's, runs before the next
  connection: depth-first, in the trigger's tick. A constant `list store` fed only by `[send <name>(` boxes becomes
  those boxes holding the list -> `[s name]` (the `list store` a comment). The sends are then ordinary synchronous
  sends on whatever path the patch takes, with that path's tick rule (static, queue: tick start; a mid-tick host call
  at the next tick start, rule H).
- **Timed path, a changing stored list** (`control/sim.rs`, `Some("send")`): the print events are ordinary events of
  the send's instant instead of `deferred` ones, so no `tdv_*` table is emitted. Gated by `PD_LS_SEND_SYNC` (false on
  the branch; `harness/testdata/pdsends-cycle114/pdprint109-sync.patch` sets it and updates
  `lower/pdprint_cycle109_tests.rs`, which pinned the deferral).

Tests: `lower/queue_delivery_tests.rs` `pd_semi_sends_same_tick_in_order`, `pd_semi_send_depth_first`,
`pd_list_store_send_same_tick` (host blocks 64 / 512 / 32 / 37); `lower/timed_delivery_tests.rs`
`pd_list_store_send_synchronous_timed` (with the patch); `control/pdsends_cycle114_tests.rs` (the rewrite; hvcc mode
unchanged).

Limits (C6): a `list store` whose list changes is still refused on the run-time queue, and one whose receiver feeds
anything but `print` on the timed path; a `;` part with a `$` / numeric receiver name, a glued `;` or an empty message
keeps hvcc mode's handling. Sub-patch `;` boxes are rewritten at the box's own depth, but no probe renders one.

## `env~` / `threshold~` -> control as built (cycle 115, w1-envthr, D2, rule S)

Evidence: `35ea9b65:harness/evidence/pdenvthr-cycle115/RESULTS.md`; research rule S (`docs/RESEARCH-pd-host-timing.md` section 1).
Pd 0.56-5 (`src/d_ctl.c:596-860`, `x_acoustics.c:24-32`): both objects compute in their DSP perform routine and send
through a clock set with delay 0 during `dsp_tick`, when Pd's time is the tick end, so the message runs at the next
tick start; where in its tick a crossing fell is lost.

What changed (libpd and pdlang mode, `CompatMode::follows_pd()`; hvcc mode emits master's IR and keeps its refusals,
B116):

- **Both on the run-time queue, into any control object.** `control::c64_queue_entry` also takes a patch whose
  connected `threshold~`s are all `q_thr_source`s (a signal into inlet 0 only, messages into inlet 1); an `env~` /
  `threshold~` outlet counts as a CONTROL source for a queue-driven `sig~` / `osc~` (`q_sig_target_c62`,
  `lower/resolve.rs`). The threshold~'s state is eight queue cells (`control::QThr`: state, hi, lo, the two dead
  times, `x_deadwait`, "looking this tick", "fired this tick"); `ft1` (right inlet) stores the state and clears the
  dead time, `set` with constant atoms stores the thresholds (`lo > hi` -> `lo = hi`), anything else is a no-op as in
  Pd. Its clock's target reads the state when it runs (`threshold_tilde_tick`) and bangs outlet 0 or 1.
- **`env~` is Pd's algorithm** (`lower/queue_init.rs` `build_pd_env_init` / `build_pd_env_kernel`): window / period
  from `control::pd_env_args` (`env_tilde_new`: window below 1 -> 1024, period below 1 -> window / 2, at least
  window / 32 + 1, a period above the window kept), period rounded up to a multiple of 64. The kernel stores each
  sample and at the tick's last sample runs `env_tilde_perform` on the 64-sample block: per window slot, four lane
  sums in libpd's SSE order (`-ffast-math -O3`, disassembled), the slot shift, `x_phase`, and `powtodb` in double.
  The Hann window is computed at init as libpd computes it (`(1 - cos(i * (6.28318 / n))) / n` with gcc's
  reciprocal, in double, target libm `cos`). So the first output is the first tick's window at 64 (Pd's warm-up:
  65.9025, 91.9206, then 93.9794 for `sig~ 0.5 -> env~ 0`).
- **`threshold~` is Pd's perform, one sample at a time** (`build_pd_thr_kernel`): at a tick's first sample a positive
  `x_deadwait` loses `x_msecpertick` (`(float)(64000.0 / sr)`) and the tick is skipped, so the dead time counts whole
  ticks; otherwise the first crossing of the tick flips the state, sets the dead time and marks the clock.
- **The clocks' order.** Each kernel queues its clock at Pd's time `A` at the tick's last sample, and the per-sample
  calls run in Pd's DSP order (`lower::delay::pd_dsp_order`: the sort list from the last created object, each
  source walked depth-first, an outlet's connections newest first, `d_ugen.c` `ugen_doit` / `ugen_connect`), so the
  queue's insertion order is Pd's `clock_set` order for clocks at the same time (probe e5: U, E, T).

Measured (`libpd` and `pdlang` mode vs the libpd library, 48 kHz, 4096 frames, host blocks 64 / 512 / 32 / 37): h07, h08, f83_ev07,
f83_ev08, e1 (`sig~ 0.5 -> env~ 1024 -> print`), e2 (`env~ 1024 512` and `env~ 256 100` into `sig~`), e3
(`threshold~` with 5 / 3 ms dead times re-arming on `osc~ 300`), e4 / e5 (env~ and threshold~ firing in one tick):
inf on every channel and every print line equal. hvcc-mode IR = master 9fe0eb4e on 243 rows / 997 comparisons.
`bash ci/gate.sh pdref-gate`: 0 fell in libpd and pdlang.

Limits (C6): `pd_dsp_order` covers flat patches; with sub-patches or abstractions the env~s run before the
threshold~s, each in signal order, which may order two clocks of one tick differently from Pd (not measured). The
Hann window uses the target's scalar `cos` where libpd on x86-64 calls glibc's vector `_ZGVbN2v_cos`; a weight
differs only if the two round to different binary32 values (none seen). A `threshold~` with no signal into inlet 0
(Pd's scalar `x_f`), a `set` with run-time atoms, a message into `env~`, and an `env~` / `threshold~` outlet into a
signal object other than `sig~` / `osc~` keep their refusals. A `del` landing exactly at a tick start that changes a
threshold~'s state runs before that tick's threshold~ clock, as in Pd (FIFO by set time), but no probe renders it.

## Delay-read order in any canvas and `vd~` / `delread4~` as built (cycle 117, w1-pdvd, D2)

Pd 0.56-5 (`d_delay.c`, `d_ugen.c`, `g_canvas.c` at pure-data `f009fd8d`). Evidence, probes and commands:
`35ea9b65:harness/evidence/pdvd-cycle117/RESULTS.md`; code: `crates/pdlang-codegen/src/lower/delay.rs` (`pd_writer_first`, `pd_canvas_sort`,
`pd_vd_ir`), tests `crates/pdlang-codegen/src/lower/delay/pdvd_cycle117_tests.rs`.

**The order model.** A delay reader (`delread~`, `vd~`, `delread4~`) gets `x_zerodel` = 0 when its `delwrite~`'s
`dsp` already ran in this DSP sort, else the block size (d_delay.c:284-285, 407-408). The sort number is one counter
per DSP rebuild (`ugen_start`, d_ugen.c:704), so this is the writer's position in the WHOLE chain. Each canvas sorts
its own `dsp` objects (`canvas_dodsp`): newest first, every object with no connected signal inlet starts a
depth-first walk, an object is scheduled when its last signal connection in is walked, an outlet's connections
newest first. A sub-patch or abstraction box is one object of its parent (its `inlet~` / `outlet~` are its signal
inlets / outlets) whose own chain runs where the box is scheduled; inside it an `inlet~` is a source. So two objects
are ordered by the sort of their lowest common canvas, comparing the objects of that canvas that hold them.
`pd_writer_first` builds that canvas's graph from the S5 flattening's canvas tree (`Patch::canvases`); the
flattened patch has no outlet ranks for a box, so every order of a box's signal outlets is tried and the answer must
not depend on it (else refused, B105). Refused too: a DSP loop, a signal edge from a class not known as
signal-only, an unknown canvas tree. Shared by `delread~` (cycle 105's flat rule is the root case) and `vd~`.
An `adc~` (cycle 123, R1) is a `dsp` object with no signal inlet: a source walked at its place in its canvas's list
like any other; its outlets are all signals (`35ea9b65:harness/evidence/adcorder-cycle123/RESULTS.md`).

**Emission order.** pdlang's per-sample body keeps hvcc's delay emission (reads that feed their own writer first,
or hvcc's per-graph sequence when a delay object is in a sub-patch), except that in pd modes the per-graph
sequence orders each reader against its writer as Pd does. A `vd~` whose writer Pd runs first needs this sample's
input (delay under 2 samples), so pdlang must have written it: refused otherwise (B105).

**`vd~` / `delread4~` (rule V).** Every pd-mode `delwrite~` table takes Pd's buffer (`c_n + 1` ring, cycle 105),
also when a `vd~` reads it. Per sample, `sigvd_perform` with `n` = 64: `delsamps = x_sr * in - zerodel` (`x_sr` =
`(t_float)(sr * 0.001)`), `!(delsamps >= 1.00001f)` -> 1.00001f, `> c_n - 64` -> `c_n - 64`, `+= fn` (`fn` = 63 - the
sample's index in the tick, a state cell), `idelsamps = (int)`, `frac`. In time, `bp[0]` is `x[t + 1 - m]` with `m =
idelsamps - fn + zerodel`, so `b = x[t - m]` is read at `w - m - written` on the ring and a / c / d next to it. A 0 ms
`vd~` is 1.00001 samples behind its writer when Pd runs the writer first and 65.00001 when it runs it after (FM's
`pingpong2vd~`). The interpolation's float part is evaluated in the order libpd's GCC 13.3 `-O3 -ffast-math` build
does (reassociated; `libpd-sigvd_perform.objdump.txt`), the double part as the C writes it. hvcc mode is unchanged
(IR equal to master on 386 rows / 1575 comparisons).

Limits (C6): exact while Pd's 4-point window reads samples in time order; within 3 samples of the clamp
(`c_n - 64`) Pd reads samples of the current block out of time order (written ahead when the writer runs first,
one ring lap old when it runs after) and pdlang reads its ring (not measured). Pd's `delwrite~` zeroes a big-or-small
input (`PD_BIGORSMALL`); pdlang's pd-mode write does not (not on any probe's path). An `inlet~` the parent does not
feed is dropped by the S5 flattening with its connections, where Pd keeps it as a source: the order inside such a
sub-patch can differ (not measured). A multichannel `delwrite~` / `vd~` is not lowered.

## iemgui init output at load as built (cycle 120, w2-iemguiinit, D2)

Pd 0.56-5 (`g_canvas.c`, `g_slider.c`, `g_toggle.c`, `g_numbox.c`, `g_radio.c` at pure-data `f009fd8d`). Evidence,
probes and commands: `35ea9b65:harness/evidence/iemguiinit-cycle120/RESULTS.md`; code: `crates/pdlang-control/src/control/desugar.rs`
(`iemgui_init_value`, `lower_iemgui_init`), tests `crates/pdlang-control/src/control/iemguiinit_cycle120_tests.rs`.

**What Pd does.** When a patch loads, Pd sends `loadbang` to every object that has the method (`canvas_loadbang`,
g_canvas.c:1138-1180). An `hsl` / `vsl` / `tgl` / `nbx` / `hradio` / `vradio` whose init flag is set (bit 0 of its
init argument, `iem_inttosymargs`) answers by sending its saved value from its outlet and to its send name (outlet
first): `slider_loadbang` g_slider.c:662-669, `toggle_loadbang` g_toggle.c:272-276, `my_numbox_loadbang`
g_numbox.c:608-615, `radio_loadbang` g_radio.c:524-528. The value is what the class's `_new` stored: the slider's
pixel position clipped to its size and rounded down to whole pixels, then mapped onto min..max (lin or log); the
toggle's `on != 0 ? nonzero : 0`; the number box's value clipped to min..max; the radio's saved value as it is. A
clear flag sends nothing. hvcc's GUI libraries have no loadbang, so hvcc (and hvcc mode) drop it.

**The order rule (rule G).** `canvas_loadbang(c)` first runs `canvas_loadbang` on every abstraction in `c`'s
sub-patch tree (pre-order, in creation order), then `canvas_loadbangsubpatches(c)`: each sub-patch's own
`canvas_loadbangsubpatches` (in creation order, so the innermost canvases first), then `c`'s own objects in creation
order (sub-patch boxes skipped). An init iemgui is one of its canvas's objects, so it fires interleaved with that
canvas's `[loadbang]`s in creation order.

**pdlang (libpd / pdlang mode).** `desugar_gui` ends with `lower_iemgui_init`: each init iemgui whose body is lowered
(a `float 0` body, or a `tgl` with no send / receive name left) and that has an outgoing connection becomes an init
source: its node index is taken by a NEW `loadbang` -> a NEW `[<value>(` -> the GUI body, which moves to a new index
with all its edges and its `nesting` entry. The loadbang sits at the GUI's place (index and nesting), so the init
receivers' order (`hvinit::order_init`: deeper canvases first, then file position) puts it where the GUI is. No
lower or queue file changed; hvcc mode is unchanged (IR equal to master on 1261 comparisons).

Limits (C6): pdlang orders every init receiver (iemgui or `[loadbang]`) by hvcc's rule, deeper canvases first. That
equals rule G in one canvas, in nested sub-patches and in an abstraction beside the objects of its parent, but not
when a shallower canvas comes earlier in the file than a deeper one in another branch (probe `g6_order_gap.pd`: Pd
fires `pd A`'s loadbang before `pd C`/`pd D`'s iemgui, pdlang the reverse; a pure-`[loadbang]` version shows the same),
nor for Pd's abstractions-first pass. Fixing it needs the canvas tree (and which canvases are abstractions) at the
two `order_init` callers (`control/plan.rs`, `control/build_queue.rs`). Not modelled: an init iemgui with no
outgoing connection (its value is unobserved), one whose body is not lowered (it keeps its refusal), the long class
names (`hslider`, `vslider`, `toggle`: pdlang does not lower them), and the saved state of a GUI without the init
flag (Pd keeps e.g. a slider's `x_fval` = min; pdlang's body starts at 0).

## pdlang mode: host messages at their own sample, the patch on the tick (cycle 129, w1-hostclock, B122, K4)

Everything above is libpd mode's rule and stays so (IR identical to before). pdlang mode (the `sample-clock`
deviation, docs/DESIGN-compat.md) keeps Pd's order (rules X and O: a node's time is its parent's time plus the delay,
never truncated; FIFO on equal times, the loadbang first) on an integer sample clock (2^-24-sample units, cycle 123;
since cycle 135 2^-16 of Pd's own time unit, below), and makes only host messages sample-accurate (operator decision K4).
History: cycle 124 delivered every message at its own sample; cycle 129 replaced that with this rule.

- The clock (cycle 135, w2-sclk441, `control::SClock`): an i64 count of 2^-16 Pd time units (`m_sched.c`: 14112 per
  ms), so a delay of an f32 `ms` is exact, `ms * (14112 << 16)` (`control::sclock_units`, f32 and integer only: the
  integer ms, then the fraction times 2^21, then the rest times 441), and a sample is `us = (14112000 << 16) / sr`
  units (`control::sclock_us`, exact at 22.05, 44.1, 48, 88.2 and 96 kHz). Pd's tick is libpd mode's binary32 `TPT =
  (double)((float)64 / (float)sr) * 14112000` times 2^16, held as an i64 and 32 more fraction bits
  (`control::SClockTick`, computed at init), so the tick ends are Pd's to 2^-32 units over any run. Two Pd times that
  are equal stay equal: cycles 123-134 counted 2^-24 samples from the f32 `ms * ((float)sr / 1000)`, inexact at
  44.1 kHz, which broke FascinationMachineII's `del 0.75` / `metro 1` tie at 8 ms
  (`35ea9b65:harness/evidence/sclk441-cycle135/RESULTS.md`).
- Host messages: `pdlang_send_message` sets a message at the next sample's clock time plus its delay,
  `now + units(max((float)delay_ms, 0) * per)` (`control::sclock_now`; cycle 135: `A - (-now & 63) * us +
  units(max((float)delay_ms, 0))`), delivered at its own sample `(s + 2^17) >> 24` (cycle 135: `(s + (us >> 7)) / us`):
  a host `delay_ms` of k samples lands at offset k of the next buffer (docs/STATE-ABI.md "Host message input").
- Everything the patch schedules (`del`, `metro`, `pipe`, `line`, feedback through them) is on Pd's tick rule: `A +=
  64 << 24` (cycle 135: `A += TPT` with the fraction's carry) at tick starts only, the queue is checked at every
  sample, and `pdlang_q_run` pops the head while `s < A`,
  except that a node of a host target waits until `s + eps < E` (`E` the end of the current sample,
  `control::sclock_sample_end`, `eps` 1/128 sample). So a `del` / `metro` / `pipe` / `line` node runs at the start of
  the tick holding its time; a node a host message's body schedules into a tick already begun runs at once; a patch
  node whose time is after a host message still waiting in the same tick waits for it (time order is never broken).
- Each scheduling object keeps its own clock time (`cur`), so periods do not drift and `timer` reads
  `(cur - start)` (cycle 135: `(float)(cur - start) / (float)(14112 << 16)`).
- Static schedule (`rt.rs`): each rank's dispatch time is the tick start `(s >> 30) << 6` of its sample-clock time
  (cycle 135: `64 * n`, `n` the tick holding `s` on Pd's tick, `control::SClockTick::holding`, at init).
- `line~`: a message delivered mid-tick (only a host message or its body's) starts its ramp there
  (`control::PdLine::msg_mid`), so rule L's unchanged kernel meets the running value at each tick start and reaches
  the target at the end of its last tick; a mid-tick `stop` holds the current output (`stop_mid`).
- Host output (`pdlang_host_send`'s ts) reports the node's own sample, as a `print` does (rule P).
- Unchanged in pdlang mode: `env~` / `threshold~` outputs are queued at the tick's end and leave at the next tick
  start (rule S), and `snapshot~` returns the last sample of the last whole tick. A patch-scheduled `lop~` / `hip~`
  cutoff takes effect from its tick, as in libpd mode.
- Measured: `35ea9b65:harness/evidence/pdhost-cycle129/RESULTS.md` ("The rule as built"); unit tests
  `crates/pdlang-codegen/src/lower/pdsample_cycle124_tests.rs` (rewritten in cycle 129). Cycle 135's clock:
  `35ea9b65:harness/evidence/sclk441-cycle135/RESULTS.md`, unit tests `crates/pdlang-control/src/control/sclk441_cycle135_tests.rs` (`metro` / `del`
  / two-metro ties against Pd's double clock and libpd mode at 22.05-96 kHz, reference machine and JIT).

## Control `line` as built (cycle 137, w1-pdline, D2)

Evidence: `35ea9b65:harness/evidence/pdline-cycle137/RESULTS.md`. In libpd and pdlang mode a control `line` is Pd 0.56-5's
object (`x_time.c`, read from libpd.a's `x_time.o`: `35ea9b65:harness/evidence/fm3sr-cycle136/line_tick.dis`), on the queue
only (the static path refuses `line`, as before): one `__pd_line` primitive holding Pd's state in 11 cells
(`docs/STATE-ABI.md` "Control `line`") and a `__delay` as its clock (`crates/pdlang-control/src/control/pdctlline.rs`). Every value is
computed once in double from the segment start, `(float)((double)(float)(t - s) * x_1overtimediff * (now - prevtime)
+ (double)s)`, at the node's own pd time; the tick's re-arm is `min(grain, msectogo)` (`minsd`), a grain `<= 0`
becoming 20. hvcc mode keeps hvcc's line.pd (C3; `irdiff_mode.sh hvcc --sel line` identical).

- Times: libpd mode's are Pd's f64 time; pdlang mode's the sample clock's i64 (`SClock`), with the ratio taken in
  double from the i64 differences, so with no host offsets pdlang mode equals libpd mode (K4; unit tests at 48, 44.1
  and 22.05 kHz).
- The one difference from Pd: the `__delay` word holds an f32 ms, so a segment's LAST re-arm (`msectogo < grain`, a
  double) is rounded UP to the next f32. That tick then runs at or just after Pd's (within half an f32 ulp of a ms
  below the grain, 0.013 Pd units for a 20 ms grain) and outputs `targetval` as Pd's does; it falls into a later
  64-sample tick than Pd's only when the target time lies that close below a tick end. Not seen in any probe or row.
- Messages: a float is `line_float`; `stop`; `set f` (`A_FLOAT`: without a float, no call); a list of two or more
  atoms is `obj_list` (atom 1 the ramp time, atom 2 the grain, then atom 0); inlet 1 `line_ft1`, inlet 2 the grain
  (a plain float inlet). A bang, a symbol or another selector does nothing, as in Pd (which prints an error).
- Limits (C6): a re-entrant feedback (the line's output reaching its own inlet in the same dispatch) is refused by
  the queue's static expansion, as on master with hvcc's line.pd (probe `p137_feedback`). `line_stop`'s pre-0.48
  compatibility branch is not built (pdlang has no compatibility level).

## The timed plan on the tick (cycle 146, w1-timedtick, D2 / G6, K4)

Evidence: `35ea9b65:harness/evidence/timedtick-cycle146/RESULTS.md`. A patch whose control the timed plan lowers (path 2; e.g.
any `snapshot~` / `threshold~`, `control/timed.rs` `has_sigctl`) delivered each event at hvcc's own sample in both pd
modes, mid-tick: `loadbang -> del 6 -> [1( -> sig~` with an idle `snapshot~` on the `sig~` changed at sample 288, where
Pd changes it at 256 (31.75 dB, `35ea9b65:harness/evidence/exprleg-cycle145/RESULTS.md` section 4). What changed:

- `lower/rt.rs` `build_timed_init`: in libpd and pdlang mode each event's delivery sample (`tev_ts`,
  docs/STATE-ABI.md 4o) is the first sample of the tick holding its Pd time `s` (`TEvent::pd`, rule X: each event's
  own logical time, unchanged). libpd mode: Pd's f64 tick ends, `A_k <= s < A_(k+1)` with `A` accumulated by TPT
  (`control::pd_effect`, at init by `pdlang_tev_pd_tick`). pdlang mode: the tick holding `s` on the sample clock with
  Pd's binary32 tick (`control::SClockTick::holding`, the static schedule's rank arithmetic, now shared as
  `pd_sclock_tick_ir` / `pd_tick_start_ir`). The delivery test (`ts <= now` per sample), the event order, the decision
  tree, `timer` values and rule P's stamps are unchanged; `snapshot~` keeps its cell (the last sample of the last
  whole tick), so a bang at a tick start reads the tick before it, as Pd. hvcc mode: unchanged (same IR).
- Unchanged: the deferred `list store` sends (4qa-4qe) keep their delivery rule; `threshold~`'s bangs keep rule S.
- `block_loop_kind` still excludes timed plans (`lower/abi.rs`). Whether they could take the block loop now:
  `35ea9b65:harness/evidence/timedtick-cycle146/RESULTS.md`.
- Unit tests: `crates/pdlang-codegen/src/lower/pdtimed_cycle146_tests.rs` (`del 2 / 4 / 6` into `sig~` with a `snapshot~`, 48 and
  44.1 kHz, host buffers 64 / 37 / 1 / 512: the pd modes at 64 / 192 / 256 and 64 / 128 / 256, hvcc at its own sample).

Limits (C6): the pdlang-mode time is `round(s * 2^16)` of the f64 `s`, exact for every sum of delays whose ms has at
most 21 fraction bits (`control::sclock_units`); a finer ms could put an event one unit (2^-16 Pd units) from the
static schedule's own sum, a tick off only when that unit straddles a tick end (nothing measured reaches it). The
delivery stays in table order (hvcc's): where a leaf orders an event of a later tick before one of an earlier tick, the
second waits for the first (no row shows such a leaf). libpd mode's init counts ticks from 0 per event (O(s / TPT)).

## The scalar-class `/~` as built (libpd and pdlang mode)

Rule (`src/d_arithmetic.c`, `over_new`, `scalarover_perform`, `scalarover_perf8`): a `/~` with a creation argument (any
atom; a symbol is 0) is Pd's scalar class. Its right inlet takes floats; the divisor `g` is the argument, then the
float last sent there, read once per tick. The perform routine takes the reciprocal once, `if (f) f = 1./f;` rounded to
float (`scalarover_perf8`'s `1.f / g`, the `divss` in libpd.a, gives the same value), and multiplies every sample by it.
So the output is `x * (1/g)`, which on most inputs is an ulp from the correctly rounded `x / g`; a `g` of 0 is a multiply
by 0 (an infinite or NaN sample gives NaN). A `/~` without an argument is the vector class: the right inlet is a signal
(a float there sets that signal), `over_perform` divides per sample, 0 where the divisor is 0.

Code: `lower/build.rs` `pd_div_scalar_nodes` lists the scalar-class `/~` boxes of the patch before the front-end passes
(`insert_binop_vars` clears the argument of one whose right inlet takes messages and puts a message-driven `sig~`
there, which on its own would read as the vector class) and `build_graph_module_inner` writes them as the module
metadata `pdlang.pd_div_scalar`; `eval.rs` lowers a listed `Signal::Div` to the reciprocal (a constant for an argument,
`g == 0 ? 0 : 1/g` from the `sig~` cell otherwise) and an `fmul`. hvcc mode writes no metadata and keeps hvcc's guarded
division. Tests: `lower/eval/pdover_tests.rs` (the JIT against the model, both classes, both pd modes, hvcc mode); suite
rows `tests/cases/qtick.mk` `pqtick_a` .. `pqtick_c` exact in both pd modes.

Not modelled (C6), both from libpd.a's `-ffast-math` x86-64 build: the vector class's `over_perf8` is `rcpps` and one
Newton step (`(r + r - (g * r) * r) * x`, masked to 0 where `g == 0`), not a division; and `expr~`'s vector loop calls
glibc libmvec's `_ZGVbN4v_<f>f` (here `tanf`), not the scalar `<f>f`. Both were checked bit for bit against Pd's renders
of the FFT corpus patch qtfm1's filter coefficients (every one of 48128 samples). The lowering's IR is target-neutral
until emit, so an `rcpps` or a libmvec call (x86-64 only) is a target-dependent lowering not attempted here; row
`pqtick_d` holds the measure.
