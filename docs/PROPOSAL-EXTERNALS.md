# Proposal: Pd externals support as a new phase

> The design that answers this proposal's open questions, picks the first externals and the target library, and plans the build is `docs/DESIGN-externals.md`.

This document is the mechanism the externals design was built from; `docs/DESIGN-externals.md` supersedes its
sections 3 and 4 where they differ.

## 0. Reconciliation with the block-unit seam as built

The block-unit seam (`docs/DESIGN-block-unit.md`) is built more richly than this document's section 3 sketch. What it
means for externals:

- **The seam is the signal half of external integration.** A unit is the block-rate callable this proposal's signal
  seam needs: `DESIGN-block-unit.md` section 2.6 ("A unit whose body pdlang did not emit") keeps the signal-edge seam
  open for a unit body pdlang did not generate, as `(symbol, in-vector count, out-vector count, N, state bytes)` —
  essentially this proposal's descriptor, framed as a "body kind". Externals reuse the unit cut (segments / taps /
  levels / `Signal::UnitOut`), they do not re-invent it.
- **Feedback needs no new design.** The cut check (Pd's DSP-loop sort, refuse a true signal cycle naming the member)
  and the rule that a unit behind a `delwrite~`/`delread~` or previous-block `r~`/`catch~` is legal (the tick edge
  breaks the cycle) apply to an external unit unchanged.
- **Host-placed state holds for a unit.** Every unit's buffers and state are in host-placed ctx blocks via
  `StateAlloc` (`DESIGN-block-unit.md` section 5), no run-time allocation. So an external's `init` serves its state
  from a ctx block whose size is fixed at descriptor time (creation args are patch constants), not from a run-time
  `malloc`; a size not known at descriptor time is refused.
- **Externals inherit the tick-start host-message deviation (`DESIGN-block-unit.md` Q1).** A block unit makes pdlang
  mode deliver host messages at the tick start, not at their own sample, because a per-sample split cannot cross a
  segment boundary. A patch using an external unit therefore takes the libpd-style tick-start delivery, listed as a
  `docs/DESIGN-compat.md` deviation.
- **The control seam is not part of the block-unit seam.** The control seam of section 3.2 (the queue calls an
  external message method; `outlet_*` injects back into the queue), the generic runtime and the generated per-external
  descriptor (section 3.3) are designed in `docs/DESIGN-externals.md` on top of the signal seam.
- **The target library is a curated subset.** The library inventory counts ~201 compiled cyclone and ~400 ELSE class
  names pdlang does not know, many GUI or multichannel: the library is a subset chosen by the descriptor generator's
  coverage, not a whole library. "cyclone-sized" is the scale, not a literal whole-cyclone target.

Sections 1-5 are read with section 0's corrections.

## 1. What and why

A Pd *external* is a compiled C object (`.pd_linux` / `.dll` / a `.o`/`.a` in our AOT world) built against Pd's
`m_pd.h` API — not an abstraction (a `.pd` patch, which pdlang already inlines). Externals are how the Pd world
ships most non-core functionality. Supporting them turns pdlang from "compiles vanilla + hvcc's surface" into
"compiles real-world patches that pull in third-party objects."

Two steps, incremental value:

- **A handful of working externals (proof of mechanism).** A small set (3-5) of real, widely-used externals,
  picked for coverage of the mechanism (at least one signal-only, one control-only, one MIXED signal+control object),
  lowered end to end: a patch using them compiles, links, runs on native + wasm, and (where feasible) on the OWL
  device. Value: proves the whole path — descriptor, runtime, both seams, link — on real code.
- **A larger library (proof of scale).** Extend to a substantial external library. The natural target is the
  compiled-C **cyclone** objects that hvcc's `pd2hv` does NOT already cover. (pdlang already lowers the cyclone
  objects hvcc supports, as hvcc abstractions, `docs/HVCC-SCOPE.md`; this is the remainder: cyclone's real C
  externals outside hvcc's `pd2hv` surface. "cyclone-sized" is the scale, not necessarily cyclone itself; `else` is
  an alternative of similar scale.) Value: shows the mechanism scales past a curated handful to a maintained
  third-party library.

## 2. Dependency: this comes after the block-unit seam

The signal half of external integration IS the block-unit seam (`docs/DESIGN-block-unit.md`) built for the FFT
cluster: break the fused per-sample loop at a boundary, buffer the signal edges, call a block-rate body, resume.
Externals reuse that seam rather than inventing their own, and add the SECOND seam (control) and the externals runtime/descriptor
machinery on top of it.

## 3. The mechanism

An external is not a single signal `perform` in the common case. Grounded in Pd's object model:

### 3.1 Externals are mostly control-rate, and routinely MIXED-kind
Most externals are control-rate (no `~`, no signal processing): they register message methods (`class_addmethod`
for bang/float/list/symbol) and emit through outlets on a message. Signal externals (`bonk~`, `sigmund~`,
`fiddle~`) are the minority, and even they are MIXED — `bonk~` has a signal inlet and CONTROL outlets. Pd has no
"signal object vs control object" split: an object has some signal lets and some control lets, in any combination,
each let's kind fixed at creation (`CLASS_MAINSIGNALIN`, `signalinlet_new`, `outlet_new(&x, &s_signal | &s_bang)`).

### 3.2 So external support is TWO seams + a shared per-instance handle
- **Signal seam (= the block-unit seam).** For signal lets: pdlang buffers the connected signal edges into scratch and
  calls `perform(handle, in, out, n)` once per block, inside the fused-loop break. State in a host-owned ctx slot
  (host-placed); `perform` is the only thing called per block.
- **Control seam (block-header / queue level).** For control lets: when pdlang's run-time queue (`pdlang_q_run`,
  the `QStmt` dispatch) delivers a message to a let the descriptor marks control, it calls an external MESSAGE
  METHOD (`ext_float(handle, f)`, `ext_list(handle, argc, argv)`, ...). When the external calls `outlet_*`, the
  runtime must inject a new message event back INTO pdlang's queue so downstream objects see it. The outlet->queue
  injection is the harder direction and must fit the queue's statement model (`QStmt`, `MAX_QUEUE_STMTS`).
- **Shared handle.** One `init` per instance returns a handle; `perform` (signal) and the message methods
  (control) share it, exactly as Pd keeps all of an object's state in one struct.

A pure control external uses only the control seam (no `perform`). A pure signal external uses only the signal
seam. A mixed object uses both on the same handle.

### 3.3 The externals runtime is GENERIC; the descriptor is per-external and GENERATED
- **Runtime (generic, written once).** An `m_pd.h` emulation: `class_new`, `signalinlet_new`, `inlet_new`,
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
  a GENERATOR: compile the external against the runtime on a dev host, run its constructor under an instrumented runtime
  that logs each `signalinlet_new`/`outlet_new` and its kind; that transcript is the descriptor. Variadic externals
  (let shape depends on creation args) need per-arg probing or a captured arg->shape rule — an open question for
  the first variadic external.

## 4. Open questions
1. External selection: which 3-5, chosen to exercise signal-only, control-only and mixed? (Candidates
   from the `extra/` set already in the known-class list: `sigmund~`, `bonk~`, `fiddle~` (signal/mixed); a
   control pick TBD.)
2. Verification bar: externals are NOT in hvcc, so NOT bit-exact vs hvcc. Judge vs vanilla Pd (libpd with the
   real external loaded) under a tolerance leg, like the owl/inexact legs? Define the leg.
3. OWL: which externals cross-compile to `thumbv7em`? Some use libc/FS/threads and cannot. The first set should include at
   least one that does, to prove the device path; the rest may be native/wasm only, listed.
4. The outlet->queue injection (control seam exit): does the queue's `QStmt` model admit an external injecting a
   message mid-dispatch, or does it need a new statement kind / a raised cap? This is the hardest single piece.
5. Trust surface: a generated descriptor with a wrong let kind or a runtime bug is a memory-safety issue in GENERATED
   code. The generator should cross-check (symbol presence at link, let-kind sanity) and refuse on mismatch rather
   than trust blindly.
6. Scope line: is third-party/arbitrary external support in, or only a curated set pdlang's generator has processed? Recommend: curated-set first (generator-processed,
   descriptors committed), arbitrary user-supplied externals a later sub-decision.

## 5. What is asked
The mechanism in section 3 (two seams + generic runtime + generated descriptor, internal realization a direct call
with typed ctx state, no function-pointer struct for pdlang's own units) is the proposed shape;
`docs/DESIGN-externals.md` is the design built from it.
