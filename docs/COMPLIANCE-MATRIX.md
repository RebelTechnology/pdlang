# pdlang — Language Compliance Matrix

> **Owner: the JUDGE.** Updated once per judge cycle (see `tasks/TASKS.md` →
> "Standing judge duty: compliance matrix"). This is the single at-a-glance map of
> how much of the hvcc Pd object surface pdlang actually covers — the concrete,
> per-object expression of **G1 (parity)** and **G3 (real compiler: Rust parser +
> LLVM IR)**. It is DERIVED from verified evidence, never aspiration: a row only
> leaves `none` when the judge has reproduced the evidence itself (C6).
>
> **Parity definition (Charter):** the object surface below is hvcc's own
> `core/hv2ir/HLang*.py` set; "feature parity" (G1) = pdlang passes hvcc's
> `tests/pd/**` vectors for these objects under the SNR-cluster oracle.
>
> Last updated: **cycle 7 (judge wake — ACCEPT of the A4-independent bench
> methodology cycle).** Cycle 7 changed NO emitted DSP code (methodology + docs only:
> diagnosed the bench opt-level posture, proved debug-vs-release emit the
> byte-identical DSP object, documented the residual asymmetry). The osc~ kernel is
> still the cycle-4/5/6b byte-identical 0-fast-math form (C2 guard 4/4, I reproduced
> the emitted IR this wake: 0 fast-math tokens, `diff` vs the committed evidence IR =
> empty), and osc~ audio verification stays **native inf dB / wasm inf dB** — I re-ran
> `ci/run.sh full` on the accepted cycle-7 tree (exit 0). The expr/`if` rows now carry
> the **Phase-5 (D26)** note (own phase, native parser, not hvcc integration); no
> count change. The note below about cycle 6b stands verbatim.
>
> _(cycle 6b note, retained):_ Cycle 6b added NO new object and NO fast-math; it
> changed only the native emit path's BACKEND `OptimizationLevel` (`Default`→
> `Aggressive`), which alters instruction selection but left osc~ audio parity
> bit-identical. The osc~ kernel is still the cycle-4/5 byte-identical 0-fast-math
> form (C2 guard 4/4, judge-reproduced), and osc~ audio verification stays
> **native inf dB / wasm inf dB** — I re-ran `ci/run.sh full` on the accepted
> master tree (`0ffa1ed`) this wake and it passed (native inf + wasm inf). Reflects what is VERIFIED as of the cycle-2 ACCEPT
> (native Slice 0) + cycle 3 ACCEPT (wasm32 Slice 0) + cycle 4 ACCEPT (ARM thumbv7em
> EMIT+LINK; ARM *run* descoped per Plan D16 — native+wasm is the Phase-1 bar). The
> thumb cells below are therefore `emit-only` (object emitted via pdlang's own
> inkwell TargetMachine + links with arm-none-eabi ld), NOT an audio-verified
> target: there is no ARM SNR number and D16 drops the ARM run gate. pdlang has NO
> Pd parser yet (D4: Slice 0 hand-builds the graph), so every "parser" cell is
> `none` by construction until Phase 2 begins the parser — that is expected, not a
> regression.

## Legend

**Parser status** — does pdlang's own (Rust) front end turn this Pd object into
the internal graph? (G3)
- `none` — not handled; no parser exists yet, or the object is unrecognized.
- `stub` — recognized/accepted by the parser but not fully lowered (placeholder).
- `partial` — common forms handled; creation args / edge cases missing.
- `full` — all hvcc-supported forms of this object parse to the correct graph.
- `n/a (hand-built)` — currently constructed directly in IR by the Slice-0 code
  path, NOT via a parser (D4). Counts for G1/G2 on that slice, NOT for G3.

**Audio verification status** — has the object's signal output been checked
against hvcc through the SNR-cluster oracle? (G1) Per target, since FP lowering
differs (C1).
- `none` — never rendered / never clustered against hvcc.
- `isolated` — verified only inside a larger slice, not on its own test patch.
- `native` / `wasm` / `thumb` — passed the oracle (≥90 dB, length-asserted) on
  that target. `inf` = bit-identical. Multiple targets listed when proven on each.
- `FAIL <dB>` — rendered and clustered but below the 90 dB threshold (with a gap
  hypothesis in the notes).

A row is **compliant** only when parser = `full` AND audio = passing on every
target that object is expected to run on. `n/a (hand-built)` is explicitly NOT
compliant for G3 — it is a slice proof, not language coverage.

---

## Signal objects (the DSP hot path — G1/G4 priority)

| Pd object | Role | Parser | Audio verification | Notes |
|---|---|---|---|---|
| `osc~` | cosine oscillator | n/a (hand-built) | native inf, wasm inf; thumb emit-only | Slice 0. hvcc impl = int-phase phasor + 5th-order poly sine + `fmaf`; pdlang matches op-graph exactly → bit-identical. thumb object emitted via pdlang's own inkwell TargetMachine (true `vfma.f32`, 0 fast-math) + links; ARM *run* descoped (D16), so no thumb SNR. |
| `phasor~` | sawtooth phase ramp | n/a (hand-built) | isolated (inside `osc~`) | Phase accumulator proven as part of Slice 0; no standalone `phasor~→dac~` cluster yet. |
| `*~` | signal multiply | n/a (hand-built) | isolated (inside Slice 0) | Scalar/vector multiply emitted in IR; not yet clustered on its own patch. |
| `+~` | signal add | none | none | Trivial once the binop path generalizes; not emitted standalone yet. |
| `-~` `/~` | signal sub / divide | none | none | SignalMath family; not started. |
| `dac~` | audio output sink | n/a (hand-built) | native, wasm; thumb emit-only | Output buffer write proven on Slice 0 (channel-major geometry). thumb emitted+linked (part of the slice object); ARM run descoped (D16). |
| `adc~` | audio input source | none | none | Needs input-buffer plumbing in the render shim. |
| `line~` | signal ramp generator | none | none | SignalLine — control→signal; needed early for envelopes. |
| `noise~` | white noise | none | none | SignalNam; RNG determinism matters for the oracle (pin seed). |
| `sig~` | constant → signal | none | none | SignalVar. |
| `lop~` `hip~` | 1-pole lo/hi-pass | none | none | Pd `libs/` abstractions over `rpole~`-style cores. |
| `rpole~` `cpole~` | raw 1-pole (real/complex) | none | none | SignalRPole/CPole — **feedback recurrence**, serial (G4: no SIMD win). |
| `biquad~` | 2-pole/2-zero filter | none | none | SignalBiquad — feedback; the filter workhorse. |
| `samphold~` | sample & hold | none | none | SignalSamphold. |
| `snapshot~` | signal → control sample | none | none | SignalSample. |
| `delread~` `delwrite~` `vd~` | delay line read/write/variable | none | none | SignalDel1 + delay buffer; feedback-capable. |
| `send~` `receive~` `throw~` `catch~` | signal bus | none | none | Signal routing, not arithmetic. |
| `tabread~` `tabread4~` `tabwrite~` `tabplay~` `tabosc4~` | table signal I/O | none | none | SignalTabread/Tabwrite/Tabhead + HeavyTable. |
| `expr~` `fexpr~` | signal expression | none | none | **OWN PHASE 5** (operator D26), NOT in Phase-3 breadth. A mini-language compiler; Phase 5 builds pdlang's OWN parser + inkwell IR emitter (NOT hvcc's expr→C/bitcode — the earlier "prebuilt bitcode" note is superseded by D26), first step a Rust/LLVM expr-engine research spike. `fexpr~` has a per-sample feedback recurrence (serial). |
| `env~` | envelope follower | none | none | SignalEnvelope. |
| `lorenz~` | Lorenz attractor | none | none | SignalLorenz (OWL fork extension; check presence in mainline). |

## Control / message objects (cold path — correctness, not speed)

| Pd object | Role | Parser | Audio verification | Notes |
|---|---|---|---|---|
| `+` `-` `*` `/` `pow` `min` `max` etc. | control binop | none | n/a (control) | ControlBinop. "Audio verification" n/a — verify via hvcc control test vectors, not SNR. |
| `>` `<` `==` `!=` `>=` `<=` | control comparison | none | n/a (control) | ControlBinop. |
| `sqrt` `abs` `exp` `log` `sin` `cos` `tan` etc. | control unop | none | n/a (control) | ControlUnop. |
| `float`/`f` `int`/`i` | number box / storage | none | n/a (control) | ControlVar. |
| `bang`/`b` | bang | none | n/a (control) | — |
| `message` (msg box) | message send | none | n/a (control) | ControlMessage. |
| `send`/`s` `receive`/`r` | control bus | none | n/a (control) | ControlSend/Receive. |
| `pack` `unpack` | list pack/unpack | none | n/a (control) | ControlPack. |
| `list` (append/prepend/split/…) | list ops | none | n/a (control) | ControlList. |
| `route` `select`/`sel` `moses` | routing/branch | none | n/a (control) | ControlSlice / ControlSwitchcase. |
| `spigot` `change` `swap` | gating/utility | none | n/a (control) | — |
| `delay`/`del` `metro` `timer` | timing | none | n/a (control) | ControlDelay — scheduler-coupled. |
| `random` | control random | none | n/a (control) | ControlRandom — determinism: pin seed for tests. |
| `print` | debug print | none | n/a (control) | ControlPrint. |
| `loadbang` | init bang | none | n/a (control) | ControlSystem. |
| `tabread` `tabwrite` `tabhead` (control) | table control I/O | none | n/a (control) | ControlTabread/Tabwrite/Tabhead. |
| `midiin` `notein` `ctlin` `makenote` … | MIDI | none | n/a (control) | hvcc `libs/` abstractions — large, deferred. |
| `if` / `expr` (control) | control expression | none | n/a (control) | ControlExpr / ControlIf — shares the `expr` grammar; part of the Phase-5 expr work (D26), not Phase-3 breadth. |

## Rollup

| Metric | Count | Of surface |
|---|---|---|
| Signal objects parsed (`full`) | 0 | ~22 |
| Signal objects hand-built & audio-verified ≥1 target | 3 (`osc~`, `*~`, `dac~`) + `phasor~` isolated | — |
| Signal objects audio-verified on ALL target(s) online (native+wasm) | 2 (`osc~`, `dac~`) | — |
| Control objects parsed (`full`) | 0 | ~25 |
| Objects fully compliant (parser `full` + audio pass all targets) | **0** | — |

**Reading this honestly:** pdlang has proven the *vertical pipeline* across all
three targets — native + wasm **RUN** bit-identical to hvcc (inf dB), and ARM
thumbv7em **emits + links** from the same IR (run descoped, D16) — **NOT** object
breadth. Zero objects are "compliant" in the G3 sense because there is no parser
yet (by design, D4). Phase 1 (three targets on the slice) is COMPLETE; from here
Phase 2 measures perf vs hvcc and only later (Phase 3) starts the Rust parser and
object breadth, so the matrix will stay mostly `none` through Phase 2 and fill in
dependency order; its job from here is to make that breadth — and any silent
drift — impossible to miss.

## Maintenance protocol (for the judge)

1. Once per judge cycle, after verifying the engineer's work, update every row
   whose status the cycle's VERIFIED evidence changed — and nothing you did not
   reproduce yourself (C6).
2. Bump "Last updated" to the current cycle; keep the rollup counts in sync.
3. When a new object is first touched, add its row (don't leave it implicit).
4. If an object regresses (was passing, now fails), set it to `FAIL <dB>` with
   the measured number and a gap hypothesis — never silently downgrade to `none`.
5. Source of truth for the object surface is hvcc `core/hv2ir/HLang*.py` +
   `generators/ir2c/`; when hvcc upstream moves, reconcile the row set.
