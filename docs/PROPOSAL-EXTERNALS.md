# Proposal: Pd externals support as a new phase (operator, 2026-11-20)

> The design that answers this proposal's open questions, picks DEL8a's externals and DEL8b's library, and plans the build is `docs/DESIGN-externals.md`.

Status: PROPOSAL for the Planner to charter. Externals are a NON-GOAL today
(`crates/pdlang-front/src/pdtree.rs`, `VANILLA_PD_CLASSES` comment: "a third-party external ... is a non-goal").
This document proposes making them a goal as a NEW phase/deliverable (provisionally M10 / DEL8), after the
existing deliverables. It is a charter change to `GOALS.md`, which is why it comes to the Planner as an
operator proposal, not a backlog item. Nothing here is scheduled; the ask is a scoping decision.

CHARTER UPDATE (operator, 2026-11-20): GOALS.md has been edited this session — DEL8 added, the externals non-goal
narrowed, the compiled-C / G3 carve-out written. This proposal is now the DESIGN BACKING for that charter, not a
request to charter. See section 0 for how it was reconciled with the block-unit seam as actually built (B134).

## 0. Reconciliation with B134 as built (operator review, 2026-11-20)

This proposal was written BEFORE the B134 spike ran. The spike (resolved; `docs/DESIGN-block-unit.md`, commits
`3e82a117` design + `46b0a4b2` the cut) built the signal seam more richly than this document's section 3 sketch.
What the real seam confirms, and what it changes for externals:

- **CONFIRMED — the seam is the signal half of external integration.** The spike's "unit" is exactly the block-rate
  callable this proposal's signal seam needs: `DESIGN-block-unit.md` section 2.6 ("A unit whose body pdlang did not
  emit") explicitly keeps the signal-edge seam open for a unit body pdlang did not generate, as
  `(symbol, in-vector count, out-vector count, N, state bytes)` — essentially this proposal's descriptor, framed as
  a "body kind". Externals reuse the BT1 cut (segments / taps / levels / `Signal::UnitOut`), they do not re-invent it.
- **CONFIRMED — feedback needs no new design (my section 3 open question Q1 is answered).** The spike added an
  acyclic cut check (Pd's DSP-loop sort, refuse a true signal cycle naming the member) and the rule that a unit
  behind a `delwrite~`/`delread~` or previous-block `r~`/`catch~` is legal (the tick edge breaks the cycle). An
  external unit inherits this unchanged.
- **CONFIRMED — K8 / host-placed state holds for a unit, exactly as the Planner flagged for externals.** The spike
  puts every unit's buffers and state in host-placed ctx blocks via `StateAlloc` (`DESIGN-block-unit.md` section 5,
  D121), no run-time allocation. So an external's `init` must serve its state from a ctx block whose size is fixed
  at descriptor time (creation args are patch constants), NOT from a run-time `malloc` — the K8 reading the Planner
  asked me to confirm. Confirmed: externals follow the unit's host-placed-state rule; a size not known at descriptor
  time is refused.
- **NEW CONSTRAINT externals inherit — the K4 host-message deviation (`DESIGN-block-unit.md` Q1).** A block unit
  forces pdlang mode to deliver host messages at the TICK START, not at their own sample (K4), because a per-sample
  split cannot cross a segment boundary. Any patch using an external (a unit) therefore takes the libpd-style
  tick-start delivery, listed as a `docs/DESIGN-compat.md` deviation. This was not in the original proposal; it is a
  real cost of the seam that externals share.
- **UNCHANGED — the control seam is still future work the spike did not build.** B134 built only the SIGNAL seam
  (for FFT / reblocked canvases). The CONTROL seam of section 3.2 (queue calls an external message method;
  `outlet_*` injects back into the queue) is untouched and remains the hard piece (the Planner expects a new
  dispatch statement kind + a fixed-capacity injection buffer with a K8 cap, not a change to the queue unrolling).
  The generic shim and the generated per-external descriptor (section 3.3) are also unbuilt. So the externals design
  spike (the first DEL8 task) still has to design the control seam, the shim, and the descriptor generator on top of
  B134's signal seam.
- **DEL8b target sharpened.** The library inventory (`35ea9b65:harness/evidence/libinv-2026-11-12/`) counts ~201
  compiled cyclone and ~400 ELSE class names pdlang does not know, many GUI or multichannel. DEL8b must be a CURATED
  SUBSET chosen by the descriptor generator's coverage, not a whole library. "cyclone-sized" is the scale, not a
  literal whole-cyclone target.

The rest of this document (sections 1-5) stands as the forward design, read with section 0's corrections.

## 1. What and why

A Pd *external* is a compiled C object (`.pd_linux` / `.dll` / a `.o`/`.a` in our AOT world) built against Pd's
`m_pd.h` API — not an abstraction (a `.pd` patch, which pdlang already inlines). Externals are how the Pd world
ships most non-core functionality. Supporting them turns pdlang from "compiles vanilla + hvcc's surface" into
"compiles real-world patches that pull in third-party objects."

Two deliverables, incremental value:

- **DEL8a — a handful of working externals (proof of mechanism).** The loop selects a small set (3-5) of real,
  widely-used externals, picked for coverage of the mechanism (at least one signal-only, one control-only, one
  MIXED signal+control object), and lowers them end to end: a patch using them compiles, links, runs on native +
  wasm, and (where feasible) on the OWL device. Value: proves the whole path — descriptor, shim, both seams, link —
  on real code, and gives real patches that previously refused.
- **DEL8b — a larger library (proof of scale).** Extend to a substantial external library. The natural target is
  the compiled-C **cyclone** objects that hvcc's `pd2hv` does NOT already cover. (IMPORTANT: pdlang ALREADY lowers
  the cyclone objects hvcc supports, as hvcc abstractions — the `cyclone` DEL7 leg, `docs/HVCC-SCOPE.md`. DEL8b is
  the REMAINDER: cyclone's real C externals outside hvcc's `pd2hv` surface. The Planner should pick the actual
  target library; "cyclone-sized" is the scale, not necessarily cyclone itself. `else` is an alternative of similar
  scale.) Value: shows the mechanism scales past a curated handful to a maintained third-party library.

## 2. Dependency: this comes AFTER B134 (the block-unit seam spike)

The signal half of external integration IS the block-unit seam that B134 (cycle 241 spike) designs for the FFT
cluster: break the fused per-sample loop at a boundary, buffer the signal edges, call a block-rate body, resume.
Externals reuse that seam rather than inventing their own. So this phase is sequenced AFTER B134 lands and the
seam is proven on fft~ — starting externals first would duplicate that design. The externals phase adds the
SECOND seam (control) and the shim/descriptor machinery on top of B134's signal seam.

## 3. The mechanism (corrected through operator review, 2026-11-20)

Earlier framing treated an external as a single signal `perform`. That is WRONG for the common case. Corrections,
grounded in Pd's object model:

### 3.1 Externals are mostly control-rate, and routinely MIXED-kind
Most externals are control-rate (no `~`, no signal processing): they register message methods (`class_addmethod`
for bang/float/list/symbol) and emit through outlets on a message. Signal externals (`bonk~`, `sigmund~`,
`fiddle~`) are the minority, and even they are MIXED — `bonk~` has a signal inlet and CONTROL outlets. Pd has no
"signal object vs control object" split: an object has some signal lets and some control lets, in any combination,
each let's kind fixed at creation (`CLASS_MAINSIGNALIN`, `signalinlet_new`, `outlet_new(&x, &s_signal | &s_bang)`).

### 3.2 So external support is TWO seams + a shared per-instance handle
- **Signal seam (= B134's seam).** For signal lets: pdlang buffers the connected signal edges into scratch and
  calls `perform(handle, in, out, n)` once per block, inside the fused-loop break. State in a host-owned ctx slot
  (ESC17 placement); `perform` is the only thing called per block.
- **Control seam (block-header / queue level).** For control lets: when pdlang's run-time queue (`pdlang_q_run`,
  the `QStmt` dispatch) delivers a message to a let the descriptor marks control, it calls an external MESSAGE
  METHOD (`ext_float(handle, f)`, `ext_list(handle, argc, argv)`, ...). When the external calls `outlet_*`, the
  shim must inject a new message event back INTO pdlang's queue so downstream objects see it. The outlet->queue
  injection is the harder direction and must fit the queue's statement model (`QStmt`, `MAX_QUEUE_STMTS`).
- **Shared handle.** One `init` per instance returns a handle; `perform` (signal) and the message methods
  (control) share it, exactly as Pd keeps all of an object's state in one struct.

A pure control external uses only the control seam (no `perform`). A pure signal external uses only the signal
seam. A mixed object uses both on the same handle.

### 3.3 The shim is GENERIC; the descriptor is per-external and GENERATED
- **Shim (generic, written once).** An `m_pd.h` emulation: `class_new`, `signalinlet_new`, `inlet_new`,
  `outlet_new`, `dsp_add`, `outlet_float`/`bang`/`list`, `clock_*`, the atom/symbol system. Same for every
  external; one auditable library linked by all of them. Only a tiny per-external glue maps pdlang's init/perform/
  message seam onto the external's `new` routine and its `dsp_add`-registered perform.
- **Descriptor (per-external, generated).** The compile-time facts pdlang needs to emit IR: `{ symbol, inlet
  kinds[], outlet kinds[] }` — the class's maximum let shape and each let's kind (signal/control). Everything else
  is derived or deferred: the COUNT of buffers comes from the patch wiring (only connected signal lets get
  buffers); STATE SIZE is the external's job (`init` allocates, returns a handle — pdlang stores one `void*`);
  SYMBOL RESOLUTION is the linker's/host's job (pdlang emits undefined references to the three/more symbols; static
  link on OWL, static or dynamic on native). `init` takes in/out masks of which lets the patch wired, so the
  external allocates only for those.
- **The pd->pdlang gap (the crux).** Pd DISCOVERS the descriptor by EXECUTING the constructor at patch-load
  (`setup()` + `new()` create the lets as a side effect). pdlang needs the descriptor as a STATIC input BEFORE
  codegen and will not run arbitrary C at compile time. So the descriptor is produced once, at integration time, by
  a GENERATOR: compile the external against the shim on a dev host, run its constructor under an instrumented shim
  that logs each `signalinlet_new`/`outlet_new` and its kind; that transcript is the descriptor. Variadic externals
  (let shape depends on creation args) need per-arg probing or a captured arg->shape rule — an open question for
  DEL8a's first external.

## 4. Open questions for the Planner (and for DEL8a's design task)
1. External selection for DEL8a: which 3-5, chosen to exercise signal-only, control-only and mixed? (Candidates
   from the `extra/` set already in the known-class list: `sigmund~`, `bonk~`, `fiddle~` (signal/mixed); a
   control pick TBD.) The loop selects; the operator asked the loop to choose.
2. Verification bar: externals are NOT in hvcc, so NOT bit-exact vs hvcc. Judge vs vanilla Pd (libpd with the
   real external loaded) under a tolerance leg, like the owl/inexact legs? Define the leg.
3. OWL: which externals cross-compile to `thumbv7em`? Some use libc/FS/threads and cannot. DEL8a should include at
   least one that does, to prove the device path; the rest may be native/wasm only, listed.
4. The outlet->queue injection (control seam exit): does the queue's `QStmt` model admit an external injecting a
   message mid-dispatch, or does it need a new statement kind / a raised cap? This is the hardest single piece.
5. Trust surface: a generated descriptor with a wrong let kind or a shim bug is a memory-safety issue in GENERATED
   code. The generator should cross-check (symbol presence at link, let-kind sanity) and refuse on mismatch rather
   than trust blindly.
6. Scope line: does DEL8 change `GOALS.md` (externals become a goal), and is third-party/arbitrary external support
   in, or only a curated set pdlang's generator has processed? Recommend: curated-set first (generator-processed,
   descriptors committed), arbitrary user-supplied externals a later sub-decision.

## 5. What is asked of the Planner
A charter judgement: accept externals as a new phase (M10 / DEL8) with the two deliverables above, sequenced AFTER
B134, OR defer / reject with reasoning. If accepted: add the DEL8 rows to `GOALS.md`/`PLAN.md`, and make the FIRST
task a design spike (reusing B134's seam output) that answers section 4 and picks DEL8a's externals — not a build
task. The mechanism in section 3 (two seams + generic shim + generated descriptor, internal realization a direct
call with typed ctx state, no function-pointer struct for pdlang's own units) is the operator's proposed shape;
the Planner should pressure-test it.
