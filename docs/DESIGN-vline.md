# `vline~` in libpd and pdlang mode

pdlang lowers vanilla Pd's `vline~` in libpd and pdlang mode on the run-time control queue. hvcc mode refuses the
class, as hvcc does. Source lines below are Pd 0.56-5, `src/d_ctl.c` at f009fd8d; the arithmetic is the one
libpd.a's `-ffast-math` build runs (`objdump -d` of `d_ctl.o`).

## Pd's object

- State (`t_vline`, 228-244): `x_value`, `x_inc`, `x_targettime` are doubles; `x_target` is a float; `x_inlet1`
  (ramp time) and `x_inlet2` (delay) are the two float inlets, reset to 0 after each float; a linked list of segments
  (`t_vseg`: `s_targettime`, `s_starttime` doubles, `s_target` float). Times are ms of logical time since the box was
  made (`clock_gettimesince(x_referencetime)`).
- A float (`vline_tilde_float`, 322-391): `inlet1 = max(x_inlet1, 0)` (libpd.a's `maxss`, so a NaN reads as 0),
  `starttime = now + inlet2`, `f = 0` if `PD_BIGORSMALL(f)`. A negative delay sets `x_value = f` and stops (jump and
  stop). Otherwise the new segment (start `starttime`, target time `starttime + inlet1`) is inserted (336-385):
  appended after the tail when the tail starts earlier, or at the same time with the tail instantaneous and the new
  one a ramp; else it supplants the head when the list is empty, the head starts later, or at the same time unless
  the head is instantaneous and the new one a ramp; else it replaces from the first later segment by the same test,
  or is appended when there is none. Every branch frees what follows the new segment, so the new segment is always the
  tail.
- `stop` (309-320): clears the list, `x_inc = 0`, the inlets 0, `x_target = x_value`, `x_targettime = 1e20`. A bang,
  any other symbol, or a non-float into a float inlet makes Pd post an error and changes nothing (no method).
- The perform (246-307), once per 64-sample tick at top level: the block's time starts at `logicaltimenow - 64 *
  msecpersamp` and steps by `msecpersamp = 1000 / sr` per sample; per sample, every head segment with `starttime <
  timenext` is taken (jump to the target of a past segment first, then a jump for a zero-length segment, else `f +=
  (timenext - start) * incpermsec` and `inc = incpermsec * msecpersamp`), then a reached target holds; the output is
  `(float) f`, then `f += inc`.

## Lowering

- Control (`control/vline.rs`, `control/qsim.rs` `send_vline`): a pd-mode `vline~` whose every edge comes from a
  control object into inlet 0, 1 or 2 is a queue signal target with `vline_words(cap)` cells: `x_value`, `x_inc`, the
  running sample time, `x_targettime` (1e20 at init), `x_target`, the two inlets, the ring's head and count, the
  dropped-segment post flag, pdlang mode's Pd clock (`VL_SYS`), then `cap` segments. Since every insertion keeps a
  prefix and appends, the list is a ring: an insertion sets the count to the kept prefix plus one, the perform consumes
  from the head. A float into inlet 1 / 2 is a `Store` into its cell; into inlet 0 a float is `QStmt::PdVline` (the
  float method at the dispatched node's time), a list stores its second and third atoms into the inlets first (Pd's
  `obj_list`, later atoms dropped), `stop` is `QStmt::PdVline` with no float. A bang, another symbol, or a non-float
  into a float inlet emits Pd's error post as an `error` print (`vline~: no method for '<sel>'`, `inlet: expected
  'float' but got '<sel>'`).
- Codegen (`lower/eval/vline.rs`): two internal functions, `pdlang_vline_float` (the insertion) and
  `pdlang_vline_sample` (one sample of the perform), called from the queue body (`lower/queue_gen.rs`) and from the
  block loop after each sample's due messages (`lower/abi.rs`), the box's value seeded into the memo as a queue
  `line~`'s is. `control::vline` holds the same functions in Rust, the reference the unit tests compare with a direct
  port of d_ctl.c (`control/vline_tests.rs`).
- Routes: a patch with such a `vline~` builds on the run-time queue (`plan.rs` `build_static_family`, before the
  static schedule): load-time messages run at logical time 0 as Pd's loadbang does, later ones at their delivery's
  logical time. The static loadbang schedule does not model `vline~`: a patch the queue refuses keeps the static
  schedule's text.
- Time: a message's time is `cur / 14112` (libpd mode, Pd's f64 clock) or `cur / (14112 << 16)` (pdlang mode's sample
  clock). The perform's time at a tick start is the queue's tick end `A` in libpd mode; in pdlang mode each box sums
  Pd's `SYSTIMEPERTICK` (`(double)(64.0f / sr) * 14112000`, `src/m_sched.c:22-23`, 367-386) itself, since the sample
  clock holds the tick end exactly where Pd's double sum rounds.
- Inside a `switch~` canvas that does not reblock (docs/DESIGN-control-runtime.md section 48 item 4): Pd's messages still store segments while the canvas is off, and only the perform is skipped, so the
  value and slope freeze and the first tick on again takes each segment whose start passed (the perform re-bases its
  block time on the logical time at every tick, `x_lastlogicaltime`, `src/d_ctl.c:255-260`). pdlang's perform call is
  taken only while the canvas's flag is on (`lower/switch.rs` `SWITCH_LINES`, `abi.rs` `CtlRt::line_gates`); it
  re-bases at every tick start already, and `VL_SYS` grows outside the branch, so nothing else changes. The
  `swv_a`-`swv_c` rows of `tests/cases/swvline.mk` (static `del`s and the run-time queue) are exact and line-exact
  vs libpd in both pd modes.

## The segment cap

Pd's list is unbounded. Here a box holds `cap` pending segments: the most local messages of any message box wired
straight into its left inlet (each may add a segment in one instant), and at least `VLINE_MIN_CAP` = 32. An insertion
that would keep `cap` segments before the new one drops the new segment (the list is unchanged; the inlets still
reset), and the box's first drop prints `vline~: segment list full, segment dropped` once. docs/DESIGN-compat.md
`vline-cap`; the `pvl_cap` row.

## What stays refused

hvcc mode; a signal into a `vline~` (Pd's has no signal inlet; `vline_shape_refusal`); a `vline~` inside a `switch~`
canvas that reblocks (`SWITCH_ARGS_REFUSAL`) or inside a reblocked (`block~`) canvas (`unit/region.rs`: not built); a symbol atom inside a list into
it, a message held in a run-time symbol, an empty message.

## Results

- libpd mode: every `pvl_*` row of `tests/cases/vline.mk` and the task probes are inf dB and line-exact vs libpd.
- pdlang mode: inf and line-exact except where a segment's start comes from a patch-timed message whose Pd time is a
  rounded double sum (`pvl_metro` 148.40 dB, `pvl_del` 196.85 dB): docs/DESIGN-compat.md `vline-time`.
