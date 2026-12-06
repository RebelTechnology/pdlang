# RESEARCH — where vanilla Pd applies host messages, and signal -> control timing (cycle 107, w2-pdhost; B105 step 3 part 4; G6)

Status: research only, no compiler change. It answers `docs/DESIGN-pd-ticks.md` section 5 ("Unknowns": host messages,
signal -> control, the deferred `list store` send) and section 3 items 3-4, and the judge's open questions 1-2 there.
Evidence: `35ea9b65:harness/evidence/pdhost-cycle107/` (`RESULTS.md` has the commands and the full table; 13 probes, 25 renders).
Reference: libpd 0.16.1 / Pd 0.56-5 (pure-data `f009fd8d`, the pins of `docs/TOOLCHAIN.md`). `file:line` is in Pd's
`src/` unless it names `z_libpd.c` (libpd's `libpd_wrapper/`). Rules T (tick), X (exact time), O (order) and L
(`line~`) are `docs/DESIGN-pd-ticks.md` section 1. `A` is Pd's logical time at the end of the last computed tick
(`pd_systime` between ticks); `s` is a message's exact Pd time.

Tooling added this cycle: `harness/pd_render_driver.c` takes `--events FILE` (`<sample> float|bang <recv> ...`, `note`,
`ctl`) and `--host-block N`; the driver sends a host block's events before computing it. N a multiple of 64 calls
`libpd_process_float(N / 64)` per block; any other N (OWL's 32 or 37) emulates a buffering libpd host that computes
only the whole ticks a block still needs. `harness/pdref.py --pd-events FILE --pd-host-block N` passes them to the pd
render only. With either option the driver also prints Pd's logical time before each console line (`pd_time: ms=`).

## 1. The measured rule per path

**H (host message).** libpd runs a host message at once, on the calling thread, between ticks: `libpd_float` ->
`pd_float` on the receiver (`z_libpd.c:318-334`), `libpd_bang` (`:304-315`), `libpd_noteon` -> `inmidi_noteon` (`:524-532`)
-> `pd_list` on `#notein` (`x_midi.c:169-179`), `libpd_controlchange` -> `inmidi_controlchange` (`:534-542`; `x_midi.c:240-250`).
Nothing is queued or time-stamped. `libpd_process_float` then runs `sched_tick` once per 64-sample tick (`z_libpd.c:181-203`,
`:195`), and `sched_tick` sets `pd_systime` to the tick end before `dsp_tick` (`m_sched.c:365-390`, `:386-388`). So:

- a host message takes effect at the **first sample of the next tick libpd computes**, and runs at Pd time `A`, the
  end of the last computed tick. For a host that calls libpd per block of `bs` frames, `bs` a multiple of 64, that is
  the start of the host block it was sent before: `effect = n0`. For a buffering host (block not a multiple of 64,
  ticks computed on demand): `effect = 64 · ceil(n0 / 64)`, `n0` = the first frame of the host block. Both are one
  formula: **`effect = 64 · ceil(n0 / 64)`** with `n0` the host call's first frame.
- measured (h01, h03-h05, h09, h13; 48 kHz): sends at 0 / 1061 / 2112 / 3172 take effect at 0 / 1024 / 2112 / 3136 (bs 64),
  0 / 1024 / 2048 / 3072 (bs 512), 0 / 1088 / 2112 / 3200 (bs 32 and 37). Every path the same: `sig~`, `phasor~` frequency,
  `line~` start (h02; the ramp then lasts 7 ticks, rule L), `notein`, `ctlin`, `r name @hv_param ...` (Pd creates it and
  ignores the extra atoms; `receive` takes one `A_DEFSYM`, `x_connective.c:364-366`).
- **A delay set by a host message counts from `A`** (h11): `del 5` from a send at 1061 fires at `s = A + 240` samples,
  `A` = 1024 (bs 64 / 512) or 1088 (bs 37), so 1264 / 1328 -> tick 1216 / 1280 (rule T). `clock_delay` adds the delay
  to `pd_systime` (`m_sched.c:113-119`), which between ticks is `A`. This is what cycle 106's queue does with
  `pdlang_send_message` (`A + 14112 · ms`): confirmed for a send at a tick boundary. pdlang's `A` at a mid-tick call is
  the end of the tick in progress (`A` was advanced at that tick's start), which is the buffering host's `A` too
  (h11 bs 37: 1088 = 64 · ceil(1036 / 64)); this equality is derived from DESIGN-pd-ticks "Step 2 as built", not rendered
  against pdlang (no pdlang render this task).

Real Pd (the standalone scheduler, not libpd) polls the GUI and MIDI between ticks by wall clock (`m_sched.c:490-491`;
`s_midi.c:495-508`, `:429-460` dispatches queued MIDI whose time-stamp is due). Its host timing depends on real time and
is not reproducible, so libpd is the reference here (as for every pdref render).

**P (`print` time).** Pd prints carry no time stamp. Pd's logical time while a print runs (`clock_getlogicaltime`,
`m_sched.c:147-150`) is the message's exact time: `s` inside a clock callback (h12: `del 10` prints at 10 ms = sample
480.0, though its effect sample is 448), `A` for a host message (1024.0 / 2048.0 / 1088.0 by host block, as rule H), and
`A + delay` for a delay a host message set (1264.0, 2288.0, 1328.0).

**S (signal -> control).** A signal object that sends a message from its perform routine does it through a 0-delay
clock: `env~` (`d_ctl.c:686-687`, output in `env_tilde_tick`, `:713-716`) and `threshold~` (`d_ctl.c:804-840`, `:818`, `:832`;
output in `threshold_tilde_tick`, `:797-802`). During `dsp_tick`, `pd_systime` is already the tick end `A_(k+1)`
(`m_sched.c:386-388`), so `clock_delay(0)` sets `s = A_(k+1)` and the message runs at the start of the **next** tick
(`sched_tick`'s `c_settime < next_sys_time`, `m_sched.c:369-370`). Measured: a step at 448 (tick 7) gives `env~ 64 64`'s
output at 512 (h07) and `threshold~` -> `del 0` -> `sig~` at 512 (h08; the `del 0` re-arms at the same `s` and runs in
the same tick). The crossing's position inside its tick is lost; `threshold~`'s dead time counts whole ticks
(`x_msecpertick`, `d_ctl.c:809-810`, `:845`). `snapshot~` is the other way round (h06): its perform routine stores the
LAST sample of each tick (`d_ctl.c:454-463`, `:476`: `s_vec + n - 1`) and a bang outputs it (`:480-483`); a bang that runs
at tick start `64k` (rule T) returns the sample at `64k - 1`. Measured: `metro 10` bangs effective at 448 / 960 / 1408
/ 1920 return the counter's samples 447 / 959 / 1407 / 1919.

**D (`list store` send, `;` message sends).** Synchronous: `list store`'s `send` calls `pd_list` on the receiver at once
(`x_list.c:373-397`, `:388`, `:394`), and a message box's `; recv ...` is `binbuf_eval` at click/bang time
(`g_text.c:407-409`). Effect in the same tick as the trigger, depth-first: h09 (host bang at 1061, bs 64 / 512) 1024 / 1024,
h10 (`del 10`) 448 / 448. Pd defers nothing here.

## 2. Recommendation per path for pdlang's libpd mode (`-fcompat=libpd`)

| Path | hvcc / pdlang hvcc mode today | Pd (measured) | Recommendation for libpd mode |
|---|---|---|---|
| Host message, no delay (`pdlang_send_message`, host params `@hv_param` / `@owl`, MIDI `notein` / `ctlin` / ...) | at the sample the host sends it (its call's first frame `n0`) | `64 · ceil(n0 / 64)`, Pd time `A` | **Follow Pd**: enqueue at `s = A` (the current tick end) and deliver at the next tick start, as the queue does for messages with a delay. A call at a tick boundary (`n0 % 64 == 0`: every call of a host with a 64-multiple block) is then delivered at `n0`, the same sample as hvcc mode; a mid-tick call (OWL 32 / 37) is delivered up to 63 samples later. |
| Host message with a delay | `n0` + truncated delay | `s = A + 14112 · ms`, rule T | **Keep cycle 106's queue** (`A + 14112 · ms`): matches h11 at tick boundaries; render a mid-tick call against the bs 37 driver to confirm. |
| `print`'s reported time | hvcc's sample (truncated delay sums) | logical time `s` (sub-tick exact; not the delivery sample) | **Report Pd's logical time**, `floor(s · sr / (1000 · 14112))` samples (or ms if the print ABI ever carries ms): for integer-sample delays this is hvcc's value (480 for `del 10`), for fractional / accumulating ones it is Pd's exact time. Not the tick-start delivery sample that cycle 106's queue reports (448). A print of a host message reports `A`. If the judge prefers no change, keep hvcc's value with a note: Pd itself prints no time. |
| `env~`, `threshold~` -> control | hvcc's own timing (not measured here) | next tick start after the block that produced it | **Follow Pd**: set at `s = A` (tick end) during the tick, deliver at the next tick start (cycle 106 already does this for `env~`; extend it to `threshold~`). |
| `snapshot~` | hvcc's own (not measured here) | bang at tick `k` returns sample `64k - 1` | **Follow Pd**: with tick-start delivery, the snapshot cell must hold the last sample of the previous tick, i.e. be written once per tick at its last sample, not per sample. |
| `list store` send, `; recv` message | deferred to block start (`emit_deferred_delivery`, DESIGN-pd-ticks section 2 path 2) | same tick, depth-first, no deferral | **Follow Pd**: deliver synchronously in libpd mode; the deferral is an hvcc artefact. |

A libpd-mode host call in the middle of a 64-sample tick (OWL host blocks of 32 or 37) should therefore not apply its
message at `n0`: it should be applied at the next tick start `64 · ceil(n0 / 64)`, which is what libpd behind a
buffering host does (h01 / h11 at bs 32 and 37). The cost is up to 63 samples of latency for a host parameter or MIDI
note on OWL, the latency Pd itself has. Open questions 1-2 of DESIGN-pd-ticks section 5 become: (1) a print reports
Pd's logical time (above); (2) no path needs refusing in libpd mode: every host path measured follows rule H.

## 3. Unknowns left (C6)

- ~~No pdlang render~~ (corrected cycle 108): pdlang is now rendered with the same events (`pdref.py --pd-events`
  drives it through the ctx ABI, section 4). libpd mode already delivers a host message, with or without a delay, at
  Pd's sample, also for a mid-tick call (h01 / h11 at host blocks 32 and 37: inf dB against libpd); the derivation of
  section 1 H holds.
- The buffering-host emulation is one way a libpd host can handle 32 / 37-frame callbacks (compute ticks on demand,
  latency 0-63); a host that pre-computes one tick ahead would see one tick more. libpd itself only takes whole ticks.
- Only 48 kHz; rule H has no sr term except through `A` (rule T), but no other rate was rendered.
- Not measured: `pgmin`, `bendin`, `touchin`, `polytouchin`, `sysexin`, `midiin`; `vsnapshot~` (sub-tick, `d_ctl.c:535-593`);
  `bonk~` / `sigmund~` / `fiddle~` outputs (externals in `extra/`); real Pd's wall-clock GUI / MIDI polling.
  (`env~` with a period longer than one tick: measured in cycle 115, probe e2: `env~ 1024 512` outputs at 64, 576,
  1088, ... and `env~ 256 100` every 128 samples from 64 -- each at the tick start after the block that completes a
  period, the period rounded up to a multiple of 64; `35ea9b65:harness/evidence/pdenvthr-cycle115/`.)
- hvcc's own timing for `env~` / `threshold~` / `snapshot~` and pdlang's current `snapshot~` cell update were not
  re-measured this task.

## 4. pdlang today (cycle 108, w1-pdlink; measured)

Tooling: `harness/pdref.py --pd-events FILE [--pd-host-block N]` now gives pdlang the same events. pdlang is then
rendered through the ctx ABI (`render-emit-ctx` + `harness/pdlang_param_shim.c`): per host block of N frames (default
64) one `pdlang_send_message(ctx, hash, 0, ...)` per event in the block, then `pdlang_process(ctx, out, n)`. MIDI goes
to hvcc's receivers (`note` -> `__hv_notein` [pitch, vel, ch], `ctl` -> `__hv_ctlin` [val, cc, ch]). Without
`--pd-events` the output is byte-identical to before. Evidence: `35ea9b65:harness/evidence/pdlhost-cycle108/` (`RESULTS.md`:
the commands and the baseline table, the 13 probes of section 1 plus h06b at host blocks 64, 512, 32 and 37, pdlang
in both modes; 48 kHz, 4096 frames). "hvcc mode" = `-fcompat=hvcc` (the default), "libpd mode" = `-fcompat=libpd`.

| Path (probe) | Pd (section 1) | pdlang hvcc mode | pdlang libpd mode |
|---|---|---|---|
| Host message, no delay: `sig~` (h01), `line~` start (h02), `phasor~` frequency (h03), `notein` (h04), `ctlin` (h05), `r p @hv_param` (h13) | `64 · ceil(n0 / 64)` | at `n0`, the host call's first frame: Pd's sample at host blocks 64 / 512, up to 63 samples earlier at 32 / 37 (h01 hb 37: 1036 / 2109 / 3145 vs 1088 / 2112 / 3200) | **= Pd** at all four host blocks (inf dB on every channel; h04's `osc~` channel too) |
| Host message with a delay (h11, `del 5`) | `s = A + 240`, rule T | `n0 + 240`, no tick rounding (240, 1264, ... vs 192, 1216, ...) | **= Pd** at all four host blocks (inf), mid-tick calls included |
| `print` time (h12) | logical time `s`: 480 for `del 10`, `A + 240` for host + `del 5` | hvcc's sample: = Pd at host blocks 64 / 512, `n0`-based at 32 / 37 | the delivery sample (tick start): 448 for `del 10`, 1216 / 1280 for host + `del 5`; host messages = Pd (`A`). The audio is = Pd (inf) |
| `snapshot~` (h06b) | a bang at tick `64k` returns the sample at `64k - 1`, at once | returns the sample at the bang's exact time (bang at 480 -> 481, from 481) | cycle 108: returns the sample at `64k` (449 for the bang at 448) and outputs it one tick late (from 512). **Cycle 113 (D2): = Pd** in libpd and pdlang mode (inf at all four host blocks; queue and timed paths, host bangs, two snapshot~s in one tick, `set`: `35ea9b65:harness/evidence/pdsnapshot-cycle113/`) |
| `env~` -> control (h07) | next tick start | refused ("control that reads a signal is outside the static loadbang schedule") | refused (same). **Cycle 115 (D2): = Pd** in libpd and pdlang mode (inf at all four host blocks; Pd's `env_tilde_perform`, window < 1 -> 1024 / 512, warm-up outputs from the first tick; probes f83_ev07 / f83_ev08, e1-e5: `35ea9b65:harness/evidence/pdenvthr-cycle115/`) |
| `threshold~` -> `del 0` (h08) | next tick start | refused (a `threshold~` output that reaches anything but `print`) | refused (same). **Cycle 115 (D2): = Pd** in libpd and pdlang mode (inf at all four host blocks; dead time in whole ticks, e3; the tick's env~ / threshold~ clocks in Pd's DSP order, e4 / e5: `35ea9b65:harness/evidence/pdenvthr-cycle115/`) |
| `list store` send, `; ry` (h09, h10) | same tick, synchronous | refused (`list` value computation not modelled by the static loadbang schedule) | refused (same). **Cycle 114 (D2): = Pd** in libpd and pdlang mode (inf at all four host blocks; h09, h10 and probes d1-d4: `35ea9b65:harness/evidence/pdsends-cycle114/`) |

So of the section 2 recommendations, "host message: follow Pd" and "host message with a delay: keep the queue" are
already met in libpd mode, at every host block measured. Open in libpd mode: `print` reports the delivery sample, not
Pd's logical time (cycle 109 fixed it, rule P); `snapshot~` reads the wrong sample and outputs a tick late (cycle 113
fixed it: the value cell is written at each tick's last sample and a bang outputs it at once); `env~`, `threshold~` (beyond `print`)
and `list store` are refused in both modes, so their Pd timing cannot be checked yet (cycle 114 fixed `list store`;
cycle 115 fixed `env~` / `threshold~` in libpd and pdlang mode, `docs/DESIGN-pd-ticks.md`; hvcc mode keeps its
refusals, B116).

**Cycle 114 (w2-sends, D2): rule D in libpd and pdlang mode.** `control::lower_pd_sends` (run by `desugar_gui`, so on
every path) rewrites, in the Pd modes only, (a) every message box's `; recv msg` parts into `[msg] -> [s recv]` chains
fed from the same outlet and placed right after the box's own connection, so they run when the box runs, in order and
depth-first (Pd's `binbuf_eval`; a box with no local part sends nothing to its outlet: hvcc's split reads its first
remote part as the local one); (b) a `list store` with a constant stored list fed only by `[send <name>(` boxes into
those boxes holding the list -> `[s name]` (Pd's `list_store_send`). On the timed path, a `list store` whose list
changes (`set`, right inlet; probe p52c) prints in its trigger's instant instead of at the next block start, behind
`control::PD_LS_SEND_SYNC` (off on the w2-sends branch; `crates/pdlang-codegen/testdata/pdsends-cycle114/pdprint109-sync.patch` turns
it on and updates the cycle-109 test that pinned the deferral). Measured vs libpd (48 kHz, host blocks 64 / 512 / 32 /
37): h09, h10, d1 (`metro` -> `[; ry $1(`), d2 (a 2-element stored list), d3 (two `;` sends, one triggering another),
d4 (`t b b` into two `;` boxes, from outlet 1 too), and p52c with the patch: inf on every channel, prints in Pd's order
at Pd's times. hvcc mode emits master's IR. Still refused (with the same texts as hvcc mode), causes:
- a `list store` whose list changes, on the run-time queue (`metro`, host input; row r52_04): the queue does not model
  `list store`'s state at all;
- a `list store` `send` whose receiver feeds anything but `print` (row r52_02): the timed path's compile-time model of
  the stored list reaches only prints;
- a `;` part whose receiver name holds `$` or is a number, a `;` glued to another token, or an empty remote message:
  left unrewritten, so hvcc mode's handling (or refusal) applies.

Limits (C6): native renders only, 48 kHz only, the shim's `send` carries floats only (no symbol host messages), no
MIDI kind but note / ctl. h06 itself cannot judge `snapshot~`: `rpole~ 1` (coefficient as a creation argument)
renders a constant 1 in pdlang (both modes) and in hvcc, where Pd's output is an accumulator (n + 1); h06b feeds the
coefficient as a signal instead. That `rpole~` difference was not investigated further.
