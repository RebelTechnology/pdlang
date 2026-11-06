# B-OP7 — OWL patch library: real user patches as the M1 corpus (operator, 2026-11-01)

Detail moved here from `docs/BACKLOG.md` by the cycle-89 judge (size cut); the BACKLOG item keeps the summary.

*Corpus:* `../owl-patch-repos/PatchLibrary`, the 81 published patches tagged "Pure Data" in the OWL patch library
(rebeltech.org/api, fetched 2026-11-01; 70 have a source file), pinned at local commit `a9dfd8c`. One folder per patch
(`patch.json` = the library's metadata, incl. its parameters; `INDEX.json` lists all). Authors' licences vary and are
unstated: use the corpus in place, read-only, never copy it into this repo. The main file is the first `.pd` in the
library's file list (not always right: `messydelay`'s first file is an abstraction). **ACID_Groovebox**
(`acidmachine-osm.pd`) is named in M1's acceptance (PLAN Phase 4a).

*Baseline (operator probe, `fm_report.py --only-extra --no-emcc` on master `219c4b5`; corpus file
`BASELINE-pdlang-219c4b5.txt`):* hvcc compiles 69 of 70; pdlang matches hvcc on 9 (8 of them silent with no input
events, so only a weak check), refuses 53, and 8 hit harness limits (seed mapping, `\$1` in an event, missing
`adc_input.f32`). Top refusals: a host-parameter `r` / `s` (17); "value computation is not modelled by the static
loadbang schedule" (11, `float`, `clip`); run-time / host input outside the static schedule (10); MIDI input feeding
the control graph (5); tables `tabwrite~` (3); user abstractions where pdlang does not flatten them (2). ACID_Groovebox
is refused at a run-time `r`.

*Done when:* `ci/container.sh` mounts the corpus read-only, `ci/run.sh plib` (report-only, like `fm`) prints one line
per patch with realistic parameter / audio input events, the harness limits are fixed, and the judge records the M1
share as a decision. Then order breadth work by how many library patches each fix unblocks; a patch that matches is
gated and may not regress.

*Priority:* LOW (operator, 2026-11-01: do not slow the cycles). Schedule only when it fits the current focus at no extra
cycle cost, or when Phase 3 nears its end and M1's acceptance needs the share.

## Step 1 DONE (cycle 92, `w2-plib`; judge 92 reproduced it)

`ci/run.sh plib` (report-only, `harness/plib/`, README there). Baseline on master `976a3078`:
`harness/evidence/plib-cycle92/plib-baseline-master-976a3078.txt` (per patch: `plib.json`). MATCH 4 (Wavefolder, PdSineOscTest,
_Lich_tuplet_trigger_sequencer, _LICH_VCA_and_LFO_vibratto) + MATCH-SILENT 7 (six Gate_Logic patches, MagusCVTrigger) + REFUSED 58 +
MISMATCH 0 + LIMIT 0 + HVCC-FAIL 1 (_Lich_Melsputter) = 70. Judge 92 re-ran it on `cycle92/integration` (same verdicts):
`harness/evidence/judge-probes-cycle92/logs/plib.log`. ACID_Groovebox: refused first at a plain `r` (host / run-time input), behind it six
`r Channel-*` receives and four control edges into `phasor~` inlets 0 / 1. M1 share: PLAN D106 (from w2's proposal).

Open parts (judge 92):
- (b) a `plib-gate` that FAILS when a patch that matches today no longer does (the 11 above), in `full`. Scheduled cycle 93.
- (c) a plain `r NAME` that nothing in the patch sends to, driven by the host by name hash (hvcc exposes every receiver; the OWL-legacy
  `Channel-A..E`, `Channel-Push`): the only queue blocker of 16 refused patches (Granular_Delay, Cloud_Delay, 4_saw, Fascination_I..V,
  FlynnsFrontier, PD_Sine_Wave_Tutorial, grstlzr, Jet_Engine, improved_PD_template, Roto, Flanjoe, messydelay) and a blocker of 34.
  Scheduled cycle 93. Next after it: control edges into signal objects the queue does not drive (22; with (c): ACID_Groovebox,
  PD_Phaser), signal -> control edges (13; Encrypter).
- (d) PolySequer, Randelope, laserdave-karl refused with "top-level graphs may not contain inlet~ or outlet~ objects" although every
  `inlet~` / `outlet~` sits inside a sub-patch (canvas depth 2-4); hvcc compiles all three. Probably a pdlang flattening defect.
- (e) FmPerc and Kick refused first with "a signal binop inlet has both a signal and a control connection (hvcc rejects it)" although hvcc
  compiles both: check the shape and the text.
- (f) `pdlang dev queue-diag` counts a different number of `random` objects than hvcc's C seeds (laserdave-karl, HoldStill, Grost).
- (g) Harness: a patch with no `dac~` leaves `param_hv_main.c`'s output buffer unwritten; emcc hvcc prints subnormal heap junk, which
  `plib_report.py` flushes before the bar (`subnormals-flushed=`). A zeroed buffer in `param_hv_main.c` / `pdlang_param_shim.c` would
  remove the flush; it re-keys the reference store, so do it with a stability sweep.

## (b) + (c) DONE (cycle 93, `w2-plibgate` + `w1-hostr`; judge 93 reproduced them)

`ci/run.sh plib-gate` (in `full` after the fm gate) keeps `harness/plib/gate-patches.txt`: the 11 of cycle 92 plus the 11 that (c) made
MATCH (judge 93 added them): 22. (c): a connected plain `r NAME` whose name nothing can send to is a host receiver on the ctx ABI's
run-time queue (`pdlang_send_message`: a bang and 1..4 floats, hvcc's hash, no descriptor entry; STATE-ABI "Plain host receivers").
plib on master `ed2f3a2`: MATCH 15, MATCH-SILENT 7, REFUSED 47, MISMATCH 0, LIMIT 0, HVCC-FAIL 1
(`harness/evidence/judge-probes-cycle93/logs/plib.log`). 11 of the 16 now MATCH: 4_saw, Fascination_I III IV V, PD_Sine_Wave_Tutorial,
grstlzr, Jet_Engine, improved_PD_template, Roto, Flanjoe. ACID_Groovebox is refused at a control edge into `phasor~` (B70).

Open parts added by judge 93:
- (g) extended: `param_hv_main.c` never writes the second output of a one-channel `dac~ 1` and reuses the buffer across blocks of
  different sizes, so hvcc's right channel holds the previous block's left samples (w1-hostr `logs/param_p93k0_audiodiff.log`: left
  bit-identical, right 9.9 dB). Scheduled cycle 94 with the no-`dac~` case.
- (h) the host-parameter flow checks `adc~` with `adc_ok = false` (`Project/src/control/plan.rs`, `check_lowered_classes_opts`); w1-hostr
  measured `true` there: MATCH 20 + MATCH-SILENT 8 (+6: 5_oscillator, Lich_DMTF, Liches_Brew_v1, _LICH_ADSR_envelope, addi_seq,
  _Lich_Dual_sample_and_hold), 0 MISMATCH, plib only (`harness/evidence/hostr-cycle93/logs/adc_ok_experiment.txt`). Scheduled cycle 94.
- (i) the 5 of (c)'s 16 still refused: Granular_Delay, Cloud_Delay, messydelay (`delwrite~` with 3 / 6 / 2 connections into its inlet),
  Fascination_II (`pipe`: at most 8 pending not proven, B77), FlynnsFrontier (`adc~` in the host-parameter flow = (h), then a `*~` into an
  identity `+~`).

## Cycle 94 (judge 94)

- (g) DONE (`w2-outbuf`): `harness/param_hv_main.c` and `harness/pdlang_param_shim.c` clear every output channel before every block;
  plib's subnormal flush retired (`harness/plib/README.md`); rows `harness/forms/paramvec-rows-outbuf.txt` (ob94k_dac1, ob94a_nodac).
- (h) DONE (`w1-hostall`): `adc~` in the host-parameter flow; newly matching 5_oscillator, Lich_DMTF, Liches_Brew_v1,
  _LICH_ADSR_envelope, addi_seq (MATCH), _Lich_Dual_sample_and_hold (MATCH-SILENT); judge-reproduced plib 20 / 8 / 41 / 0 / 0 / 1
  (`harness/evidence/judge-probes-cycle94/logs/plib.log`), all 28 in `harness/plib/gate-patches.txt`.
- Next blockers that changed text (`harness/evidence/hostall-cycle94/logs/plibdiff94.txt`): EggBeater (connected signal sends of more
  than one name in a signal sub-patch: the `__varwrite~f` order, B-OP3 S5); FlynnsFrontier (`*~` into the identity `+~`, part (i));
  _LICH_2LFO_GATER / LFO-06 (`*~` into a `snapshot~` with no outgoing edge, hvcc prunes before fma_replacement).
- D106 bar: 28 of 69 match (30 needed), 20 audible (20 needed: reached). ACID_Groovebox still REFUSED (B70, `phasor~` edges).

## Cycles 95-97 (moved from BACKLOG.md by judge 97)

- Cycle 95: 31 of 69 (23 + 8 silent), 0 MISMATCH, 31 gated; D106 reached. (i) `delwrite~` fan-in DONE.
- Cycle 96: 33 of 69 (25 + 8 silent; Cloud_Delay, PD_Phaser), 0 MISMATCH, 33 gated. First refusal per patch:
  `harness/evidence/judge-probes-cycle96/logs/plib.log` (host parameter beside a control <-> signal edge 7, MIDI couplings 5,
  `float` value computation 4, top-level `inlet~` 3, `tabwrite~` 3, signal + control into a binop 3, `pow~` 2, other 9).
- Cycle 97 (`w2-hpsig`): `snapshot~` -> `sig~` var, control -> `lop~` inlet 0 and libs/pd `line` creation args lowered; no patch
  changed verdict (33 of 69, 0 MISMATCH; `harness/evidence/judge-probes-cycle97/logs/plib.log`). Next blockers: _LICH_2LFO_GATER and
  LFO-06 (`*~` into a `snapshot~` with no outgoing edge: hvcc prunes before `fma_replacement`, quotes HP50 / HP51 in
  `harness/evidence/hpsig-cycle97/hvcc_quotes97.txt`), _LICH_Margot_Chorus and FlynnsFrontier (`*~` into the identity `+~`, HP52),
  Granular_Delay (a `*~` feeding a dead `*~`), TralfamadorianDelay (`pipe` 8-slot bound, B77), Pluck (`delread~` delay time, B86 (b)).
- Open findings (d)-(f): `inlet~` / `outlet~` inside sub-patches refused as top-level (3 patches), FmPerc / Kick / Dustbowl binop
  text, the random-seed count; (j) EggBeater (B-OP3 S5), `pow~` (3 patches: BF-2 / BF-5).

## Cycle 99 (judge-reproduced)

- `w1-pow`: `pow~` lowered; sawcv8stamp, sawcvstnoamp, Filtremolo MATCH. `w2-binsc`: (e) FmPerc / Kick_Drum are refused because the D3
  rule reads their control-only `pd` sub-patch flat (`docs/DESIGN-parser.md` D3; `harness/evidence/binsc-cycle99/pdtree_flat_proto99b.diff`,
  measured +3 MATCH with FmDroneDelay); Dustbowl's `+~` is fed by a `pd @hv_obj __rpole~f` box.
- (k) NEW: `pd @hv_obj <type>` boxes (hvcc IR objects in OWL's Heavy-export patches: Dustbowl 227 boxes, 17 types; also 1927, Holdstill,
  Grost, SlowCollapse). The front end keeps no type for them; each needs `ir2c`'s lowering (`harness/evidence/binsc-cycle99/logs/ir_inventory.txt`).
- The `float` value computation texts (jrp-encrypter, jrp-harm-reso, quadsine) end in the queue refusing `adc~` (2) and `hsl` (1).
- Judge 99 plib (`harness/evidence/judge-probes-cycle99/logs/plib.log`): MATCH 32, MATCH-SILENT 8, REFUSED 29, MISMATCH 0, LIMIT 0,
  HVCC-FAIL 1; 40 gated. D106 bar: 40 of 69.

## Cycle 100 (judge-reproduced)

- `w1-d3`: a control-only `pd` sub-patch in a file whose `~` boxes are all in the root is flattened (`Compat::Hvcc`; `docs/DESIGN-parser.md`
  §2.18); FmPerc, Kick_Drum, FmDroneDelay MATCH. `w2-qin`: `adc~` at the queue's class checks, IEM value-GUI receives kept, `delay`'s
  extra args ignored as pd2hv does; Encrypter (jrp-encrypter) and Harmonic_Sweep (jrp-harm-reso) MATCH. quadsine now stops at the S5 order
  limit (`throw~` beside a delay line inside a signal sub-patch).
- Judge 100 plib (`harness/evidence/judge-probes-cycle100/logs/plib.log`): MATCH 37, MATCH-SILENT 8, REFUSED 24, MISMATCH 0, LIMIT 0,
  HVCC-FAIL 1; 45 gated. First refusal of the 24: (d) `outlet~` "top-level" (_Lich_Polysequencer, Karl_bird_generator, _Lich_Randelope);
  a user abstraction the flattening does not take (complexoscV2 `fold_circuit`, Quad_LFO `multi-osc`); `tabwrite~` (PD_Sampler_Looper_tutorial,
  GlitchyMonoLooper, MonoLooper); a host parameter beside a signal edge (TralfamadorianDelay, gamAray, modulAtron, Pluck, 1927); MIDI
  couplings (FmDronePoly, SlowCollapse, Holdstill, Grost); (k) Dustbowl; S5 order (EggBeater, quadsine, ChiptuneGroovebox); Fascination_II
  (`pipe`); Desktop_Sampler (a run-time `r` into a signal object); _Lich_TanhOD (`tabread~` driving a signal inlet).
- Cycle 101 schedules (d) + the two abstractions (`w1-sublets`) and `tabwrite~` (`w2-tabw`).

## Cycle 101 (judge 101, `harness/evidence/judge-probes-cycle101/RESULTS.md`)

- plib: MATCH 37, MATCH-SILENT 8, REFUSED 24, MISMATCH 0, HVCC-FAIL 1; 45 gated (unchanged).
- `w1-sublets` merged: Polysequencer, Randelope, Karl_bird_generator, complexoscV2, Quad_LFO pass the flattening and stop at true next
  blockers: `ctlin` coupling + multi-arg `s` (Polysequencer, B99 (b)); `tabread~` in a signal sub-patch (Randelope, S5 order); queue
  `float` / `@hv __switchcase` (Karl); `metro` -> `tabwrite~` (complexoscV2, signal tables); two nested queue `snapshot~`s (Quad_LFO, S5).
- `w2-tabw` blocked, unmerged: `tabwrite~` is unobservable without a reader. Its smallest next step: ONE task lowering `tabwrite~` +
  `tabread~` together on the ctx ABI (Tutorial_2-SamplerLooper then has no other blocker, w2's R2 relaxation), after a decision that
  `docs/STATE-ABI.md` §4s may cover a signal-table patch with run-time writes (no new entry point); `tabread4~` (GlitchyMonoLooper,
  MonoLooper) after. Parity rows: w2's 7 hvcc probes and quotes TW01-TW14 (`cycle101/w2-tabw:harness/evidence/tabw-cycle101/`).
  Its refusal text is merged in cycle 102 (`w2-tabwref`).
- Unchecked: _Lich_tuplet_trigger_sequencer's hvcc trace count fell 18 -> 9 lines (stays MATCH; probably the per-run hvcc rebuild of a
  random patch).
