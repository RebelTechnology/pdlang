# pdlang — Backlog

Planner-owned (operator decisions, 2026-10-28 and 2026-11-04: planning moved from the judge to its own planner wake). Outstanding work that is real but
**not urgent**, or that would **distract from the current focus**, parks here
instead of being scheduled into a cycle. Examples: derisking toolchain quirks
that don't block the current phase's goals (e.g. wasi-sdk `fmaf` rounding, R20),
nice-to-have refactors, tooling polish, speculative investigations.

Rules:
- Only the **planner** edits this file (parallel workers and the judge never write it). The operator may add items via a `user-session-<id>` branch (D82).
- The planner **reads this file every time it plans a cycle** (its STEP 3) and decides
  whether any item has become urgent or on-focus enough to schedule. When an item
  is scheduled, move it to *Done / scheduled* with the cycle number. Don't delete
  items silently. When an item is fully DONE, remove it from *Open*: its Done
  entry is the record. Done entries older than about 5 cycles move to
  `docs/BACKLOG-ARCHIVE.md` (the auditor does this).
- Each item: a short title, why it was deferred, what would make it urgent, and
  links (risk ID / decision / evidence path). Keep it terse: under ~1.2 KB. A
  list of refused forms or probe IDs lives in its harness file; cite the path.
- Before adding an item, extend an Open item for the same object or family
  (add a lettered part) instead of opening a new "leftovers after cycle N"
  item. Keep the Open section under ~40 KB; if it is over, merge items first.
- The backlog does not replace PLAN.md risks: a risk stays in PLAN with its
  status, and the backlog item points at it.
- Items under **High priority** are NOT parked. The planner must schedule them in the
  next cycle it authors (or split them over consecutive cycles), ahead of breadth
  work, unless an operator note says otherwise.

## High priority

(none)

## Open

- **B105 — vanilla Pd behaviour behind one pd / hvcc compatibility switch (operator, 2026-11-05; PLAN D110).** One switch
  `-fcompat=pd|hvcc` for every pd-vs-hvcc difference (B104 too), hvcc mode = today's output. Steps (A list in
  `docs/RESEARCH-pd-vs-hvcc-kernels.md`): (1) switch + `phasor~`, (2) `osc~` / `cos~` table, (4) `delread~`, (5) `noise~`: DONE
  cycles 104-106; (3) tick + `line~` ramp (`docs/DESIGN-pd-ticks.md` section 6): parts 1-3 and part 4's research
  (`docs/RESEARCH-pd-host-timing.md`) DONE cycles 105-107; (n) `pipe` bang, pdlang-side host events in pdref, call-free rounding
  DONE cycle 108; cycle 109: rule P (`print` time), (y) `phasor~` above sr/2, `osc~` cost breakdown; then the other pd host rules
  (research section 2), report, G4 call. Default flips to pd after (3). Pd-mode corpus after judge 108: inf 124, >= 90 dB 70, < 60 dB
  54 (`harness/evidence/judge-probes-cycle108/RESULTS.md`). Parked (a)-(ac): `docs/backlog/B105.md`.
  *Done when:* pd mode >= 90 dB vs pd on the covered rows, hvcc mode unchanged. *Links:* D110, G6, B104.
- **B104 — hvcc drops a signal branch through an identity binop in a sub-patch (judge 98, j98d).** `*~ 0.5` -> `pd sub`
  (`inlet~` -> `+~ 0` -> `outlet~`) -> a live `+~`: hvcc's reduce removes the identity without re-routing across `__inlet~` /
  `__outlet~` and loses the branch; pdlang plays both, as vanilla Pd should (unmeasured). 6.02 dB native + wasm (j98e, `+~ 0.5`:
  inf). G6: vanilla is the default, an hvcc-compatible mode an option. *Why deferred:* no corpus patch has the shape. *Cycle 102:*
  libpd measured j98d: snr(pd,pdlang) 66.5 dB (the `osc~` gap), snr(pd,hvcc) 7.0 dB: pdlang sides with vanilla Pd. *Urgent if:* a library / FM patch hits it. *Links:*
  `harness/evidence/judge-probes-cycle98/RESULTS.md`.
- **B103 — evaluate an independent DevX judge (operator, 2026-11-03, E1 = C; LOW priority).** The DevX suite's judged half
  (`docs/PROPOSAL-DEVX-SUITE.md` §5-§6: rubric scores by an LLM with no source access, blind labels, 3 samples, calibration) has no
  runner; the baseline is deterministic-only and the judged half does not gate M1. Evaluate how to run it independently: a
  `devx-judge` role in `loop_dispatch.py` (operator-owned), a by-hand run from `devx/README.md`, or another separate model; check
  that `devx/judge/` (rubric, judge prompt, provisional calibration scores) is enough to run it, and what it costs per run.
  *Why deferred:* operator's call (E1 = C); deterministic checks carry the M1 bar (D108 (1) (2)). *Urgent if:* the operator asks,
  or the DevX suite becomes a release gate (proposal §2 "advisory first"). *Links:* ESCALATE E1 answer, PLAN D57 / D108, `devx/judge/`.

- **B101 — hv2ir's removal cascade after a deleted `*~` (cycle 92 `w1-binop`; refusals, never a wrong output).** hv2ir deletes a `*~`
  whose k is 0 with nothing on its right inlet, with its connections, and then any binop left with nothing on its LEFT inlet
  (`hvcc_quotes92.txt` BN05, BN08). pdlang models the deleted `*~` as `+0` into a `dac~` or the right inlet of `+~ -~ /~ max~ min~` only;
  into a left inlet (f92_bz01-03), a `*~` right inlet (bz10) or any other object (judge j92_e, `lop~`) it refuses. hvcc renders silence
  for each. *Why deferred:* no corpus or library patch has the shape. *Urgent if:* a real patch does. *Links:*
  `harness/evidence/binop-cycle92/`, `harness/evidence/judge-probes-cycle92/`.
- **B100 — hvcc reference store housekeeping (cycle 90, `w1-refcache2`; B-OP1 follow-up, PLAN R29).** Nothing deletes from
  `../pdlang-cache/hvcc-refs` yet (2.7 GB after judge 90: cycle 89's base is orphaned, judge 90's `harness.py` edit re-keyed the sweep
  route). w1's retention rule (`docs/TOOLCHAIN.md`): `gc --orphans` once the new master's first `full` refilled the store, `gc
  --older-than-days 14` every ~10 cycles or above 3 GB, `--max-bytes 4e9` backstop; always `--dry-run` first. Open: who runs the first
  real `gc` (it deletes unversioned, regenerable data: C5, operator's OK), and a seed pin for FascinationMachine II-V (<= 39 s per
  `full`; a corpus decision). *Urgent if:* the store passes ~4 GB or the disk fills. *Links:* `harness/evidence/refcache2-cycle90/gc-dry-run.txt`.

- **B99 — MIDI host I/O leftovers (refusals, never a wrong output).** (a) + (c) DONE cycle 89 and (b) DONE cycle 88 (see Done).
  Left: `env~` (e88_ref_env) and `bp~` q (e88_ref_bpq) in a MIDI patch, the host-parameter path's own limits (B70, B76 (b)); `midiout`
  symbol forms mo06 / mo11 / mo16 (-> B78 BF-8 / BF-16). (d) measured cycle 93 -> B102 (High priority). (e) harness: `param_vectors.py` `write_meta` lacks hvcc's
  `filter_midi_from_out_parameters` (cycle 88 worked around it in `midi_vectors.py --audio-out-probe`); `pdlang_midi_shim.c`'s comment
  still says the module passes exactly k floats (it may pass more; output right). (f) the render-ABI path of a MIDI-output patch is
  rendered by no suite (ctx ABI only). *Urgent if:* a library patch uses one. *Links:* `progress/fragments/w2-midiout.md`.

- **B-OP7 — OWL patch library: real user patches as the M1 corpus (operator, 2026-11-01).** The 70 published Pure Data patches
  with a source file at `../owl-patch-repos/PatchLibrary` (read-only, never copied; ACID_Groovebox is in M1's acceptance). M1 share =
  PLAN D106, met cycle 95. **Cycle 101:** 45 of 69 (37 + 8 silent), 0 MISMATCH, 45 gated. Parked by D-OP6 (Phase 4b first). Open:
  signal tables (`tabwrite~` + `tabread~` together on the ctx ABI, needs a STATE-ABI §4s decision; then `tabread4~`), MIDI couplings
  (4, `ctlin` = B99 (b)), (k) `pd @hv_obj` IR boxes (5), S5 order limits (EggBeater, quadsine, ChiptuneGroovebox, Randelope, Quad_LFO),
  host-parameter edges (5), Karl's queue `float` / `@hv __switchcase`, findings (f). *Urgent if:* a real user patch or a Phase 4b
  finding needs one. Census per cycle, next blockers, patch names: `docs/backlog/B-OP7.md`.
- **B84 — `sig~ foo` compiles in pdlang, hvcc rejects it (cycle 72, `w2-forms3` sg09; an ACCEPTANCE, not a wrong output).** hvcc:
  `Heavy var cannot convert argument "k" with value "foo" to type float`; pdlang rc 0. *Why deferred:* no corpus patch has it, and vanilla
  Pd's behaviour (G6 ground truth) is unmeasured. *Urgent if:* G6 / Phase 6 measures vanilla, or a refusal audit of hvcc-rejected forms is
  scheduled. *Links:* `harness/forms/sig.md`, `harness/forms/probes/f72_sg09.pd`. (b)-(d) cycles 73-76: a `1e+39` into `print`, the 8
  batch-6 objects, `&&` / `||` compiles; hvcc's own C fails `-Werror=overflow` (`harness/forms/print.md`). (e) cycle 84 bn13: a short `bng`
  record (`bng 15 250`) compiles; hvcc's pd2hv fails (`list index out of range`). (f) DONE cycle 92 (see Done). (g) cycle 99: a connection
  into inlet 2 of `+~` `-~` `*~` `/~` `max~` `min~` compiles; hvcc: `connects to out-of-range let` (`pow~` checks it: `check_pow_lets`;
  `harness/evidence/pow-cycle99/probes/pw34_plus_inlet2_ref.pd`). One list change plus corpus-errors rows.

- **B88 — table / array leftovers after cycle 73 (`w1-fm9` limits; refusals, no wrong output).** (a) an `#X array` graph not on the
  ROOT canvas of the root file (inside a `pd` sub-canvas, `e73a`, or an abstraction file) or a `graph` holding objects: refused, hvcc reads
  it. (b) a queue `tabread` with a `tabwrite` anywhere (a mutable table), or a run-time `set` of ANOTHER table (`e73b`): refused.
  (c) DONE cycle 100 (see Done). *Why deferred:* no FascinationMachine patch needs them now. *Urgent if:* a real patch hits one.
  (d) cycle 83 batch 14: size-0 / non-numeric `table`, messages into `[table]`, extra tabread / tabwrite args, NaN index / value
  (`harness/forms/refused14.txt`; form ids in `docs/backlog/B88.md`); the refusal text is MISLEADING for all but the messages.
  (e) judge 101: the per-instance `$0` array of an inlined array abstraction has no audio proof (j101a / j101c refused, hvcc compiles;
  `harness/evidence/judge-probes-cycle101/probes/`). *Urgent if:* a route reaches it. (f) former B17: hvcc's `realloc` table growth is
  not zeroed (allocator-dependent hvcc behaviour; urgent if an hvcc delay render shows onset garbage; `progress/fragments/w1-delay.md`).

- **B86 — `t s` / a pack-stored symbol beyond a print, and the other `delread~` delay-time shapes (cycle 72; refusals).** (a) `t s` /
  a symbol into `pack` lowered only toward prints (why `trigger` / `pack` are not `full`); (b) a control float into `delread~` (Pluck;
  cycle 97 refused with its cause, design note in `progress/fragments/w2-hpsig.md` Edge 4); (c) `delread~ <name> 0`. hvcc accepts all three. *Urgent if:* a real patch hits one, or (a) is the last cause between `trigger` /
  `pack` and `full`. Detail, probe ids, links: `docs/backlog/B86.md`.

- **B83 — a silent dac~-less control patch is refused with `patch has no dac~ node` (cycle 72, `w2-forms3` pi20).** `pipe 100` given only
  `flush` prints nothing in hvcc; pdlang's fallback text (`Project/src/slice0.rs` ~6012) blames a missing `dac~`. A misleading refusal, not a
  wrong output. *Urgent if:* the clang-style diagnostics work (D57) starts. *Links:* `harness/forms/pipe.md`.
  *(cycle 84 batch 15: tg11 (an unfed tgl alone) and tg19 (hvcc's run dies) get the same text.)* *(cycle 87 batch 18: 22 more
  dac~-less control patches hvcc compiles, 10 with an EMPTY hvcc trace; `harness/forms/refused18.txt`.)*
- **B97 — `bang~` is refused (cycle 85 `w2-forms16`, 9 forms; a refusal, never a wrong output).** hvcc: one bang at sample 0 (its
  libs/pd loadbang) then one per process() call, queued by call k and delivered at the start of call k+1 stamped with call k's block
  start (quotes N25-N27, N34); goldens over 1 / 2 / 3 / 5 calls, two bang~, beside a loadbang and in a sub-patch all MATCH hvcc native +
  emcc. Both refusal texts are MISLEADING ("no dac~ node", B83; "reads a signal"). *Deferred:* no target patch uses it. *Urgent if:* a
  library patch (B-OP7) uses `bang~`. *Links:* `harness/forms/sig_bang.md`, `progress/fragments/w2-forms16.md` proposal 4.
- **B96 — INVESTIGATION: hvcc's emcc build overflows its stack in a long `until` loop (cycle 84 `w2-forms15` f84_un15; toolchain,
  operator core-library rule).** hvcc's `until` is a synchronous recursion: its emcc build traps (out-of-bounds memory) between 100 and
  200 passes, native prints N; pdlang compiles N <= 600 and refuses 800 with a "message loop" text that should say it is a depth bound.
  Not chased. *Urgent if:* a target patch loops > 100 times through `until`. *Links:* `harness/evidence/forms15-cycle84/char/char.log`.

- **B80 — FascinationMachine III / IV / I: pdlang slower than hvcc and larger ARM `.text` (cycle 71-74 bench, G4).** Native ns/sample pdlang /
  hvcc -O2 (judge 74) = III 1.10, IV 1.15, I 0.91, V 0.76; ARM `.text` III 1.47x, IV 1.20x, I 1.27x, V 0.85x
  (`harness/evidence/judge-probes-cycle74/logs/bench74_judge.log`). II (default from cycle 79, judge): 1.80x, ARM
  1.30x (`judge-probes-cycle79/logs/bench79_II_judge.log`). Cycle 74's shared queue bodies cut III / IV `.text` from 3.14x / 4.18x
  (the unrolled dispatch WAS the size driver); the rest is not investigated (unoptimised IR, D28; outlining heuristic `OUTLINE_MIN_STMTS` = 4). *Why deferred:* Phase 3 is breadth; IR opt is
  Phase 4b (B22). *Urgent if:* Phase 4b opens, or an OWL patch no longer fits flash. *Links:* BENCH-HISTORY FascinationMachine III table, B76 (d).

- **B78 — forms refused by the B-OP6 inventory (batches 1-19; refusals, never a wrong output).** Families BF-1 ... BF-30
  with their forms, probe ids and per-batch notes: `harness/forms/B78.md`; refused lists `harness/forms/refused*.txt`.
  DONE: BF-2 / BF-5 for the signal binops, BF-5 / 7 / 19 / 20 for the control binops and comparisons, BF-10 / 11,
  BF-24 / 25 / 7 for rpole~ rzero~ rzero_rev~ bp~ samphold~ vd~ delread4~, BF-29 for the 8 MIDI input objects,
  BF-5 / 31 / 2 for the six cyclone comparisons (cycle 90), BF-7 / 24 / 25 for the four cyclone bitwise objects (cycle 91),
  BF-2 / BF-5 for `+~` `*~` (cycle 92; BF-2 / BF-5 left: `pow~`). Largest open
  families: BF-22 / 23 (messages into libs/pd signal abstractions, ~84 forms), BF-8 / 16 (symbol hashes), BF-7 / BF-29
  (extra creation args hvcc ignores, incl. the 6 MIDI output objects), BF-30 (non-number output-object args).
  *Why deferred:* no corpus patch needs them; inventory first. *Urgent if:* a real patch hits one, or one fix takes an
  object to `full` cheaply (BF-7: `timer`; BF-17: `noise~`; BF-29 + BF-30: the MIDI output objects).

- **B77 — `pipe` pending-bound proofs and seed mapping: conservative refusals left after FascinationMachine II (cycles 69-79;
  never a wrong output).** (a) (b) DONE; (g) seed mapping of repeated abstraction instances only by a constructor constant
  (j79a-d stay unmapped error rows); (h) T4 knows one reset counter and one modulo gate (j78c); (f) Rule T bounds a `del`
  feeder only (j77a); (e) Rule I's window is conservative (j76a); (d) Rule R refuses a delay equal to the metro period (j75a);
  (c) pi22 correct below ~50 Hz. *Urgent if:* a library patch (B-OP7) hits one. Full text and probe paths:
  `docs/backlog/B77.md`. *Links:* DESIGN-control-runtime sections 40-44.

- **B-OP6 — per-object form inventory: drive objects to Parser `full` (operator, 2026-10-30; Phase 3).** For each object,
  inventory every form hvcc accepts from hvcc's sources (C6), one form table per object (`docs/FORMS.md`, `harness/forms/`,
  each row citing hvcc file:line, an empty vanilla column for Phase 6), one generated probe per form under the SNR / trace
  oracle, each form lowered and MATCHING or knowingly refused with a BACKLOG reference; the judge sets Parser `full` only when
  every row is lowered and matching and gated. Not the `expr` family. Batches 1-19 DONE (cycles 70-88; 151 objects, 3746
  forms; per-batch notes in the Done entries and `docs/FORMS.md`). *Urgent if:* a real patch is refused on a form of a
  `subset` object. Full original text and per-batch history: `docs/backlog/B-OP6.md`. *Links:* STATUS, GOALS G1 / G6, R26.

- **B-OP4 — selectable maths implementations: libm, hvcc, OWL fast maths (operator, D-OP1; LOW priority).** A build chooses:
  `libm` (default, D-OP1), `hvcc` (the copied `osc~` / `cos~` polynomial, `C3` / `C5`, `osc_sample`: kept until this item), `owl`
  (OWL's fast `expf` / `logf` / trig, OWL target). Needs a design note first: the kernel interface, a clang-style flag, and the C1
  bar per implementation. B105's `-fcompat=` (D110) is a separate axis (Pd vs hvcc behaviour). Not scheduled before the judge or
  operator raises it.

- **B8 — harness / CI infrastructure (B20, B44, B26 merged in, judge 94).** (a) apt pins resolve against the LIVE Ubuntu archive
  (cold rebuild OK cycle 30); (b) gated sweep wall time (cap ~240 s); (c) parallel workers' scratch collides without their own
  `KIROCREW_SCRATCH` (R19); (d) `sweep-err` REGEXes pin diagnostic wording; (e) `sweep.py`'s dead-chain fma check falls back to
  equality on hvcc's `__hv_sample_f(this, ...)`; (f) DONE cycle 102; (g) `pdtree_corpus`'s S5 check cannot fail; (h)-(j) former
  B9, B10, B16; (l) ARM link stub warnings; (m) `cycle101/w2-tabw` needs `-D` (operator); (n) `pdref.py` loose ends; (o)
  `loop/validate.py` `--help` and plib summary (operator); (p) AGENTS.md `pdcheck` line (operator); (q) no pytest in the image; (r)
  `test_bench_pd.py` in no tier (scheduled cycle 108). Details: `docs/backlog/B8.md`. *Urgent if:* a cold rebuild fails, the sweep
  leg passes ~240 s, a collision recurs, or D57 starts.
- **B11 — emsdk / emscripten artifacts have no upstream-published digest (cycle 30 w1).** The `ci/Dockerfile` sha256s for the emsdk GitHub
  archive and the emscripten release tarball are first-download measurements (node's matches nodejs.org). A changed artifact fails the build
  loudly; it cannot silently drift. Same class as B8. *Urgent if:* a cold rebuild fails on one of these checksums, or the image must be
  rebuilt elsewhere. *Links:* `progress/fragments/w1-wasm-reproof.md`, `docs/TOOLCHAIN.md`.
- **B13 — runtime coefficient messages into `biquad~` (and other control inlets of the cycle-31 filters).** Pd lets a list `fb1 fb2 ff1 ff2
  ff3` into `biquad~`'s left inlet change the coefficients at run time; hvcc routes it through `__slice`/`* -1` control objects. pdlang folds the
  creation args at compile time and hard-errors on any message edge (cycle 31). *Deferred:* needs the control/message machinery (R25 follow-up),
  not a signal-path change. *Urgent if:* a target patch (OwlProgram set) drives a filter by messages, or the control-rate scheduler work starts.
  *Links:* `progress/fragments/w1-cfilt.md`, PLAN R25.
  Cycle 81 (`w2-forms12`): biquad~'s inlet is `inlet~ -~>` (mixed) and hvcc applies a list from its sample (bq10), a control-only
  list is silent (bq11), `clear` has no effect (bq12), a one-float metro stream sets a1 only (bq20); a sixth arg is unused (bq08), a
  symbol arg renders a passthrough (bq09). Goldens in `harness/forms/sig_biquad.md`. Without args hvcc's biquad~ is a passthrough.
- **B15 — delay-line shapes refused as unverified (cycle 32; cascades and root `s~` / `r~` DONE cycle 96).** Left: `delread~ <name> 0`
  (hvcc clamps to 1 sample, = B86 (c); Pd: 0 or 64 samples, cycle 103, B105 step 4); cascaded lines with an `s~` whose input chain holds a delay read (ds14, judge j96a: refused with its
  cause; next step in `progress/fragments/w2-delsr.md` "Refusals": give `HvGraphs::before` the var-leaf class); a delay line inside a
  sub-patch with a root `s~` / `r~` (ds24); EggBeater's two send names in one sub-canvas. *Urgent if:* a library patch needs one.
  *Links:* `harness/evidence/delsr-cycle96/`, `harness/evidence/judge-probes-cycle96/`, `harness/evidence/judge-probes-cycle32/RESULTS.md` §2.
  (e) The batch-13 delay / bus forms still refused (rd08 rd21 dw08 dw10 sr05 sr07 sr08 sr10 sr17 sr18 tc05 tc08 tc10 tc17 vc21):
  `harness/forms/refused13.txt` (goldens committed).
- **B18 — vd~ shapes refused as unverified (cycle 33).** pdlang hard-errors on a `vd~` that feeds ANOTHER table's `delwrite~` (cascade)
  and on a `vd~` whose delay time is computed from a delay-line read (`delread~`/`vd~`) — hvcc's schedule order for those was not read.
  *Deferred:* not on any verbatim test's path. *Urgent if:* a target patch (OwlProgram set; chorus/flanger chains) needs it.
  *Links:* `progress/fragments/w1-vd.md`, `harness/evidence/judge-probes-cycle33/herr/h5_vdtime_from_delay.pd`.
- **B19 — control layer beyond the static loadbang subset (cycle 33 w3; umbrella of PLAN R26).** Steps 1-13 DONE in cycles
  39-50 (print, binops, `,` / `;` / buses, value objects, `list`, the static timed class, the run-time queue, abstractions,
  loadbang order, tables); history in `docs/backlog/B19.md`. What is left is tracked in its own items (B39, B49, B52-B58,
  B61, B65, B70, B71, B73, B74, B99). *Why kept:* the umbrella for R26. *Close when:* R26 closes.
- **B22 — the dac~ `+ 0.0f` costs +14.5 % on test-osc (cycle 34, R27 fix).** hvcc pays the same add; pdlang could drop it where a sign
  analysis proves the channel's signal is never −0.0 (e.g. `osc~` cosine poly: can it return −0.0?). *Deferred:* perf is Phase 4b (IR opt),
  pdlang is 0.23× hvcc. *Urgent if:* a G4 category comes out slower than hvcc, or an OWL per-sample budget needs it. *Links:* BENCH-HISTORY row 34.
  (b) cycle 99 (`w1-pow`): gcc folds hvcc's `powf(x, 2)` / `powf(x, -1)` / `powf(x, 0)` to `x*x` / `1/x` / `1`; pdlang calls `powf` (34-63 of
  48000 samples differ, 171-177 dB; `harness/evidence/pow-cycle99/logs/powfold99.log`). Emitting the same for a constant exponent is cheaper
  and closer; the set gcc folds is not quoted.

- **B28 — `dac~` channels above 2 are REFUSED (cycle 36 w1).** hvcc renders `max(channels)` output buffers; pdlang's shims are fixed
  stereo, so `dac~ 3` / `dac~ 1 2 3 4` hard-error (never a wrong render). *Deferred:* every hvcc signal test and the OWL target are stereo.
  *Urgent if:* a target patch (OwlProgram set, a multichannel OWL device) needs > 2 outputs. *Links:* `progress/fragments/w1-dacargs.md`, `Project/src/slice0.rs` `dac_channel_map`.

- **B32 — defects in hvcc itself or its test oracle (B53, B43, B64 merged in, judge 94; INVESTIGATION, operator's call to report
  upstream; no pdlang result depends on them).** (a) hvcc's control tests crash in SIMD builds (`test_array_long` alignment,
  `test_threshold` SIGSEGV); (b) test_select: hvcc's output differs from the upstream golden (pdlang = hvcc); (c) `list store` rebuild
  use-after-free (pdlang refuses the shape, `herr44_e06`); (d) the MIDI oracle's event list needs an EMPTY hvcc submodule (`midifile`;
  committed list used); (e) `pipe` / `del 1e39` hvcc aborts (cycle 45); (f) a `delread~` delay equal to its `delwrite~` length
  gives 0 delay in hvcc (Pd: full; pdlang inherits it; cycle 103 `RESEARCH-pd-vs-hvcc-kernels.md`); (g) hvcc's generator fails on
  two `delread~`s of one line (judge 103 j103e, first version, not kept or investigated). *Urgent if:* an oracle needs a SIMD hvcc build, the hvcc pin moves, or a target patch needs `list store`
  rebuilds with symbols. Full text: `docs/backlog/B32.md`, `docs/backlog/B43.md`.
- **B-OP3 — a real tokenizer and a grammar-based parser (operator, 2026-10-29).** Patch half DONE: S1-S4 + S6 (cycles
  45-49: `pdlex`, the `pdtree` canvas tree, `Compat::Hvcc`, abstractions with `$0` / `$N`) and S5 (signal sub-patches,
  cycle 62). Open: the `expr` grammar half (Phase 5, D26: a written grammar, LALR(1) or precedence climbing, compared on
  errors, maintainability and fidelity to Pd's `x_vexp`), and `file:line:col` positions in lowering diagnostics (D57,
  B57). Full original text and history: `docs/backlog/B-OP3.md`. *Urgent if:* Phase 5 opens or the D57 diagnostics
  work starts. *Links:* `docs/DESIGN-parser.md`, `docs/RESEARCH-parsers-and-grammars.md`.
- **B39 — `;` remote sends on the run-time queue (cycle 41 w2 / judge; refusals and warnings, never a wrong output).** A `;` part into
  a SIGNAL object, and any `,` / `;` / `s` reached from a `del` dispatch, are refused (e.g. `0 \; fr 440` -> `r fr` -> `sig~`, while
  `msg` -> `s fr` works; ctl41_s1, j41s). The MIDI receiver names are DONE (cycle 87, `lower_midi_remote_sends`). **Cycle 94 (B102):** a
  receive whose in-patch sender is a `;` part keeps the static plan, so the host cannot reach it: the module exports no
  `pdlang_send_message` and the compiler warns; 10 patches of w1-hostall's scan (c1 c2 c5 n3 j7 j8 f73_sr19 f73_sr25 `test-remote-msg`
  h94g; `harness/evidence/hostall-cycle94/logs/warncauses94.log`). hvcc delivers. *Urgent if:* a library or target patch sets a signal
  parameter or takes host input through a `;` box. *Links:* `progress/fragments/w2-ctlmsg.md`, `progress/fragments/w1-hostall.md`.

- **B40 — C UB in the signal-rate phasor / `osc~` step `(int)(in * f2sc)` at |f| ≥ sr/2 (cycle 42 w2 finding; judge reproduced the row).** The f32→int
  conversion overflows for frequencies at or above Nyquist, so native hvcc (gcc, x86 `cvttss2si` → INT_MIN) and emcc hvcc (wasm saturating trunc) disagree
  WITH EACH OTHER (row `o3_neg_hi`: wasm vs native-hvcc 43 903 differing; wasm vs emcc inf; native vs native-hvcc inf). pdlang's `fptosi` matches each
  target's own oracle; on thumbv7em (`vcvt` saturates) the behaviour is UNKNOWN (no ARM execution, D16) and likely differs from x86. The
  `inexact=1` in the gated sweep is this row, not a regression. *Deferred:* toolchain/C-semantics quirk, not a parity defect on any measured target
  (operator core-library rule). *Urgent if:* ARM execution (D16) lands, or a target patch drives an oscillator past Nyquist. *Links:* R15,
  `progress/fragments/w2-oscsig.md`, `harness/evidence/oscsig-cycle42/o3_neg_hi.pd`.
- **B41 — glibc `fmaxf(-0, +0)` = −0, wasi-libc / emcc = +0 (cycle 42 w1 finding).** Control `max`/`min` of a signed-zero pair is libm-defined, so
  pdlang (host glibc folding) could not match every target; it is refused (`ctl42_e06_max_signed_zero`). *Deferred:* minor libm divergence (operator
  rule); an INVESTIGATION item: is the signal `max~`/`min~` path affected on any target (its rows are inf today), and does a newer glibc/musl agree?
  *Urgent if:* a target patch feeds a signed zero into control `max`/`min`. Cycle 75 batch 6 (mx24 mx25 mn24 mn25, not run): hvcc native returns the 2nd operand on a tie, emcc +0 for max / -0 for min;
  hvcc native != emcc on 2 of 4 (`harness/evidence/forms6-cycle75/szero_emcc.txt`, reproducer `harness/forms/probes/f75_mx25.pd`).
  *Links:* `harness/evidence/ctlmath-cycle42/logs/fmaxf_signed_zero.txt`.
- **B42 — pdlang is STRICTER than hvcc on three oscillator inlet shapes (cycle 42 w2; B25 merged in).** hvcc accepts `herr42_e01` (signal +
  message into the `osc~` frequency inlet), `herr42_e02` (signal into the phase inlet) and a message into a signal-rate `phasor~`'s frequency
  inlet (cycle 35), and silently ignores one input; pdlang refuses (no wrong render). *Deferred:* conservative. *Urgent if:* a target patch has
  one. *Links:* `harness/evidence/oscsig-cycle42/herr/hvcc_on_refusals.txt`, `progress/fragments/w1-line.md`.

- **B46 — `pdparse` splits escaped spaces (`bladie\ @hv_table` → two args; hvcc keeps one) and parses a non-flattenable multi-canvas file
  flat (cycle 45 w2, D2 / D3).** *(D2 DONE cycle 47 (D95): `Compat::Hvcc` keeps one atom, the 2 carriers = hvcc's reading. D3 stays OPEN, parked for S5.)* D2: 2 files (`test-extern_table`, `test-tabwrite_hv_table`); D3: 112 files (99 hvcc `libs/`, 13 hvcc tests),
  0 in the 3 corpora. *Deferred:* S4 / S5 of DESIGN-parser. *Urgent if:* tables (`@hv_table`) or signal sub-patches are scheduled before S5.
  *Links:* DESIGN-parser §2.6.
- **B49 — run-time queue edges not characterised (cycle 46 w1 limits).** (a) a run-time delay longer than `hv_uint32_t` samples; (b) the
  sample timestamp wrapping after 2^32 samples (~24.9 h at 48 kHz) — neither is modelled nor compared with hvcc; (c) run-time ms → samples is
  converted in f64 (soft-double on Cortex-M4; no gated target exercises it on ARM). *Deferred:* no vector or target patch reaches them; long
  renders reach 1000 × 1024 samples. *Urgent if:* an OWL patch runs a metro for hours, or ARM execution of control rows starts (D16).
  *Links:* `progress/fragments/w1-ctlqueue.md` "Honest limits".
- **B55 — metro-fed delays the cycle-48 timing bound still REFUSES although hvcc accepts them (cycle 48 w2 limits).** A `pipe` longer than
  ~4 metro periods (`s48_r10`; the factor 2 covers a truncated delay at low sample rates), a metro period written at run time (`s48_r11`), a
  delay fed by two delays. Conservative (never a wrong trace). *Deferred:* no hvcc vector or target patch needs them. *Urgent if:* an OwlProgram
  patch drives a long `pipe` from a `metro`, or a tempo is set at run time. *Links:* `progress/fragments/w2-ctlstrict.md`, DESIGN-control-runtime §16.
- **B56 — print labels: `$` is refused (hvcc resolves it) and a trailing escaped space is LOST by the front end (cycle 48 w2).** `print a\$1` /
  `a\$0` refused (hvcc prints `a0` / `a1001`); `print ab\ ` parses as label `ab\` and is refused (hvcc prints `ab : 5`) — `s48_r09` is a probe
  only because it would move the `pdtree_corpus` 8-carrier assertion. *(cycle 49: the `$` half DONE (D99) — `$0` / `$N` labels = hvcc, `herr39_e04` retired; the trailing `\ ` half and delay-line `$` names stay open.)* *Urgent if:*
  a target labels prints with `$0`. *Links:* `harness/evidence/ctlstrict-cycle48/logs/labels_hvcc.log`.
- **B58 — init-receiver (`loadbang`, `[r __hv_init]`) leftovers after cycle 85 (refusals, never a wrong trace).** The priority arg and
  `[r __hv_init]` are DONE (cycle 85, `w1-init`). Left: (a) an explicit priority INSIDE a computed `depth*1000 - instance` range
  (p85_lb26 / lb28; pdlang bounds hvcc's global receive counter instead of reproducing it; hvcc's order measured); (b) a send / remote
  part / `list store` message to `__hv_init` (p85_hv14 / hv19: re-fires every init receiver, incl. libs/pd loadbangs) and a GUI receive
  named `__hv_init` (p85_hv20); (c) a host message to `__hv_init` (J25, not modelled); (d) >= 1000 nodes with several init receivers;
  `symbol <word>` (r49_02, BF-16). *Deferred:* no target patch needs them. *Urgent if:* a library patch (B-OP7) hits one.
  *Links:* `harness/evidence/init-cycle85/` (quotes J01-J30, `FULL-TABLE85.md`), `progress/fragments/w1-init.md`.
- **B57 — positions on every lowering diagnostic and warning (cycle 48 judge; driver part DONE cycles 97-98).** Left: errors naming
  a node inside an abstraction (j28: `node 1048576`, expanded `$0` names); the lowering's `pdlang: warning:` lines (no file, can exceed
  200 characters); `render-emit-* | head` panics rc 101. (b) cycle 98: `#X connect` to a missing object index is accepted silently
  (vanilla Pd: "connection failed"; hvcc unchecked), in `pdtree`. *Urgent if:* a user reports one. *Links:* `progress/fragments/w1-docs.md`.
- **B52 — test_poly is REFUSED (cycle 47).** `libs/pd/poly.pd` needs a non-flat `libs/pd` expander (8 sub-canvases, `$N` objects) AND
  run-time table access (20 run-time `tabread` / `tabwrite`). *Urgent if:* run-time tables are scheduled, or an OwlProgram target uses
  `poly`. Detail and links: `docs/backlog/B52.md`.
- **B61 — a `list store` with no outgoing connection is REFUSED, with a wrong-cause text (cycle 52 judge, j27).** `loadbang` -> `send foo` /
  `7 8` -> an UNCONNECTED `list store`, beside `s foo` -> `r foo` -> print: pdlang rc 15 "`list` (node 4): value computation is not modelled
  by the static loadbang schedule"; wiring the outlet to a `print` makes it lower and MATCH 7/7 (j27b). Removing the `s foo` changes nothing.
  Conservative (no wrong trace); hvcc's own result on j27 not measured (whether hvcc prunes an outlet-less `list store` is UNKNOWN — that
  decides the right golden). *Deferred:* no hvcc vector holds the shape. *Urgent if:* a target patch uses `list store send` with an
  unconnected store. *Links:* `harness/evidence/judge-probes-cycle52/RESULTS.md` §2.
- **B63 — host message input bounds (cycle 54 judge).** (a) `pdlang_send_message` takes 1..=4 FLOAT atoms (or a bang) and at most
  256 pending messages (hvcc: any atom type, an 11 KB ring buffer); symbols, > 4 atoms, a NaN or huge delay, and a send from inside the
  print hook are not modelled. (b) **Cycle 94 (B102):** at most 8 global + 2 `$0`-derived receives WITH an in-patch sender become host
  receivers per patch (each ~0.7 KB: five dispatch targets with the receive's body); over the limit `pdlang_send_message` returns 0 and
  the compiler warns (judge j94d); the first host receiver costs the queue runtime, ~9.1 KB (a static `s` / `r` patch now pays it).
  A shared body per name would cut the per-name cost. *Urgent if:* a host needs symbols / longer lists, a patch needs more host-reachable
  sent names, or the size cost blocks G4 on ARM. *Links:* STATE-ABI "Host message input", DESIGN-control-runtime §20,
  `harness/evidence/hostall-cycle94/logs/cost94.log`.
- **B65 — cyclone signal-object leftovers after cycles 56-57 (judge j38 + w1-cyclone / w1-cyclone2 limits).** (a) DONE cycle 57 (see Done).
  (b) DONE cycle 91 (r56_01 retired). (c) a second `snapshot~` inside a sub-canvas refused, r56_02 (hvcc
  accepts). (d) INVESTIGATION: bitwise `fptosi` of a value outside i32 (15 `ub` rows, hvcc native INT_MIN vs emcc saturating; dv30
  family). Cycle 91 ran them, not gated: 11 agree with each target's hvcc; 4 with a CONSTANT 2^31 (ba22 bo22 bx22 bn12) fold to
  `store float poison` (reproducer `harness/forms/probes/f88_ba22.pd`, `harness/evidence/cycbit-cycle91/logs/ub91.log`). (e) DONE
  cycle 59. (f) creation args on the cyclone
  trig objects (r57_01), an unconnected `atan2~` / comparison inlet (r57_02; pd2hv feeds 0) refused. Conservative (refusals, no wrong trace).
  *Deferred:* no remaining hvcc vector uses (b)-(d) (f). *Urgent if:* an OwlProgram patch does.
  *Links:* `harness/evidence/judge-probes-cycle56/RESULTS.md`, `progress/fragments/w1-cyclone.md`, `progress/fragments/w1-cyclone2.md`.
- **B76 — `env~` leftovers after cycle 64 (w1-fire2 limits + judge bench).** (a) HV_SIMD_NONE only: hvcc's SSE / AVX / NEON sums
  (block-of-4/8 accumulation, `hadd` order) are not modelled — the oracle is HV_SIMD_NONE, so a SIMD host build of hvcc would differ in the
  last bits; (b) refused although hvcc accepts: `env~` with signal fan-in, a window > 16384, an `env~` in a host-parameter or MIDI patch;
  (c) unprobed: the render ABI (`pdlang_render`) on an `env~` patch, nested sub-patch `env~` order beyond the flattened leaf order;
  (d) **G4: test-00-fire is 1.17 × hvcc -O2 (pdlang SLOWER)**, judge-reproduced (BENCH-HISTORY); likely the per-sample internal call per
  `env~` + the window sum (not investigated). *Deferred:* (a)-(c) no FascinationMachine / OwlProgram patch needs them yet; (d) is IR
  optimisation work (Phase 4b, B22 family). *Urgent if:* a gated patch needs (b), or (d) persists into the Phase-4 G4 verdict.
  *Links:* `progress/fragments/w1-fire2.md`, `harness/evidence/judge-probes-cycle64/logs/bench64_judge.log`.
  (e) DONE cycle 84 (see Done).
- **B94 — a constant NaN on the signal path is folded to +qNaN; hvcc computes it at run time (x86 -NaN) (cycle 83 `w2-forms14`; minor,
  core-library-rule style).** `f83_sn13` (inf - inf into snapshot~) prints `nan` vs hvcc native + emcc `-nan`; `f83_da18` (NaN into dac~,
  passes the B30 rule, NaN bits differ). 1 trace row of 172. The control binops already refuse a NaN result as target-defined. *Deferred:*
  a NaN-sign print difference, no audio impact. *Urgent if:* a real patch produces a NaN signal. *Links:* `harness/forms/sig_snapshot.md`.
  (b) former B7: a NaN coefficient into `rpole~` is untested (gcc may fold `a * -1.0f` to a sign flip, pdlang emits `fmul -1.0`);
  `progress/fragments/w1-sqrt-rfilt.md`.
- **B75 — `random` leftovers after cycle 63 (w1-fire1 limits + judge j55).** (a) **Harness:** `param_vectors.py hvcc_seeds` maps a seed
  only for a `random` whose range is a constant (`cBinop_k_onMessage`); with the range inlet connected hvcc emits a full `cBinop` and the
  mapper raises "seed mapping ... multiplies by ?" (an error row, never a silent mis-seed). Judge j55 (seed 5 + range 100 → 50 at run time)
  MATCHES hvcc native + emcc when the seed is passed (`judge-probes-cycle63/logs/j55_seedcheck_bypassed.log`); j55 / jn55 are listed
  ungated in `judge-probes-cycle63/paramvec-rows-ungated.txt`. (b) a `random` inside an abstraction FILE is not seed-mapped; (c) a run-time
  `seed` from a computed float is refused; (d) `h10_self_retrigger` was predicted to lower and did not (unexplained); (e) the cycle-47 refusal rows `m47_r01`..`r04` (old B54)
  were not re-checked or retired. *Deferred:* no speed
  patch or OWL patch needs (a)-(d) yet. *Urgent if:* test-02-fire or an OWL patch has one. *Links:* `progress/fragments/w1-fire1.md`.
- **B74 — signal sub-patch leftovers after cycle 62 (refusals, never a wrong output).** (a) hvcc ZERO-buffer shapes (r62_01-03:
  no signal object, an empty `outlet~`, a message into an `inlet~`); (b) `s~` / `r~` / `throw~` / `catch~` / `tab*~` inside a
  sub-patch and the other order-dependent shapes (delay family DONE cycle 66); (c) D3: sub-canvases with arrays / coords /
  graphs parsed flat; (d) an unconnected signal-binop left inlet (judge j53b; root and sub-patch answers differ in hvcc).
  *Deferred:* no hvcc vector or OWL patch needs them. *Urgent if:* an OwlProgram or speed patch hits one. Full text, probe
  ids and links: `docs/backlog/B74.md`.
- **B73 — audio-input leftovers after cycle 61 (w1-adc limits).** (a) The render ABI (`pdlang_render`, the sweep oracle path and its
  judge-owned drivers) takes no input and keeps refusing `adc~` (R6 there); (b) the host must pass `pdlang_num_inputs()` channels
  (documented, not enforced; hvcc's c2owl wrapper reads > 2 channels out of bounds too); (c) HV_SIMD_NONE only; ARM link only (R15).
  *Deferred:* the param_vectors.py oracle already gates every `adc~` row on native + wasm; no sweep row needs input. *Urgent if:* a
  benchmark or sweep row needs an `adc~` patch. *Links:* `progress/fragments/w1-adc.md`, STATE-ABI "Audio input".
- **B70 — run-time control into the signal graph: leftovers after cycles 59-60 (refusals, never a wrong output; B71 merged in, judge 92).**
  Refused although hvcc accepts: a queue message into `osc~`'s phase inlet, `phasor~` frequency from the no-parameter route, `bp~` Q,
  `vline~`, `snapshot~` / signal -> control on the queue path, a control sub-patch `outlet` on the queue; the no-parameter branch is
  chosen from a refusal TEXT (j46, r61_01). Not modelled: SIMD `sVarf_update` ramps; C-UB integer corners of run-time binops; HLangUnops
  only as `pd @hv_obj`. **Cycle 95 (`w1-ctlsig`):** `phasor~` frequency from any queue route + a constant phase, and `clip~` inlets 1 / 2,
  DONE. **Cycle 97 (`w2-hpsig`):** `snapshot~` -> `sig~` var and control -> `lop~` inlet 0 DONE. Left: a run-time phase (modulAtron,
  gamAray), `tabwrite~` (3 patches), `hip~` / other PdLibSignalGraph inlet 0 (row e97n), `osc~` inlet 0; `lop~` inlet 0 fed by signal AND
  control is refused with a wrong-cause text (judge j97a). *Urgent if:* the share is pushed past D106. `docs/backlog/B70.md`, `B71.md`.
- **B68 — host-parameter leftovers after cycle 58 (w1-hvparam limits).** (a) hvcc's WARNINGS (an unconnected extern removed, a non-numeric
  attribute) are not printed by pdlang; (b) refused although hvcc accepts: r58_04 (a symbol into an
  extern send), r58_05 (`@owl A 0 1 0.5 @owl_min 0.2`), r58_06 (non-numeric min, hvcc warns), and the PARAM_SHAPE_REFUSAL corners (numeric
  name / raw value / type token, a priority beside `@raw`, two sends of one name with different attributes); (c) **hvcc's r58_05 result
  depends on PYTHONHASHSEED** (min 0.0 or 0.2, measured by the worker): an hvcc nondeterminism, an upstream-report candidate (operator's
  call); (d) `pdlang_param_info` returns in + out entries, hvcc's `getParameterInfo` counts receivers only (documented in STATE-ABI).
  *Deferred:* no OWL patch or hvcc vector uses (a)-(d). *Urgent if:* an OwlProgram patch does, or a host needs hvcc's exact count.
  *Links:* `progress/fragments/w1-hvparam.md`, `harness/evidence/hvparam-cycle58/logs/refusals_hvcc.log`.
- **B-AUD2 — split `Project/src/pdtree.rs` into modules (auditor, 2026-11-05; G5).** One file of 217 KB, +38 KB over cycles 95-100
  (179 KB on 11-03); most library work (B-OP7) lands in it, so every front-end task reads and edits it. Same recipe as B-AUD1 (slice0 /
  control): a module root plus files, behaviour unchanged, `docs/DESIGN-modules.md` updated. *Deferred:* no task is blocked. *Urgent if:*
  it passes ~250 KB, or two workers in one cycle both need it.

## Done / scheduled
- **B105 (x) rule P (`print` reports Pd's logical time in pd mode) — SCHEDULED cycle 109** (`w1-pdprint`); **B105 (y) (pd `phasor~`
  above sr/2, j108k) — SCHEDULED cycle 109** (`w2-phasorwide`); **pd `osc~` cost breakdown for the G4 call — SCHEDULED cycle 109**
  (`w3-osccost2`, measurement only).
- **B105 (n) (`pipe` answers a bang in pd mode, 1-slot pipes), pdlang-side host events in `pdref.py` + B8 (r), call-free pd rounding
  — DONE cycle 108** (`w2-pipebang`, `w1-pdlink`, `w3-osccost`; no `rintf` on thumbv7em; native pd `osc~` still 4.24x hvcc mode on
  test-14; pd host messages already follow Pd's rule H).
- **B105 step 3 part 3 (`line~` rule L), step 3 part 4's research (`docs/RESEARCH-pd-host-timing.md`), (d) + (m) (pd-mode bench
  columns, ARM `.text`, `docs/BENCH.md`) — DONE cycle 107** (`w1-linel`, `w2-pdhost`, `w3-pdbench`; pd-mode corpus >= 90 dB vs Pd
  179 -> 194 renders, 0 moved away).
- **B105 step 3 part 2 (run-time queue ticks), the static `osc~` frequency on Pd's step, step 5 (`noise~`), the pd-mode compile check
  in `full` (`pdcheck`) — DONE cycle 106** (`w1-qticks`, `w2-oscfreq`, `w3-noise`, `w4-pdcheck`; pd-mode corpus >= 90 dB vs Pd
  146 -> 179 renders, 0 moved away).
- **B105 step 2 (`osc~` / `cos~` Pd table), step 3 part 1 (static-schedule ticks), step 4 (`delread~`) — DONE cycle 105**
  (`w1-osctab`, `w2-ticks1`, `w3-delread`; pd-mode corpus >= 90 dB vs Pd 36 -> 146 renders).
- **B106 (spectral comparison in `harness/pdref.py --spectrum`, operator 2026-11-05) — DONE cycle 105** (`w4-spectral`).

- **B105 step 1 (the switch + `phasor~` pd rounding) — DONE cycle 104** (`w1-compat`, 52 / 52 rows inf vs libpd); **step 3 design
  (64-sample message tick, `line~` block ramp) — DONE cycle 104** (`w3-ticks`, `docs/DESIGN-pd-ticks.md`).
- **`pdref.py` follow-ups (default geometry 219 -> 250 renders, `--pdlang-arg`, in-container `--bin`, kept hvcc render, lag /
  first-difference report; `ci/container.sh` mode +x) — DONE cycle 104** (`w2-pdref2`; judge 103 and w2-kernels asks).
- **B105 step 0: explain the pd-vs-hvcc oscillator / `line~` / delay gaps from Pd 0.56-5's sources — DONE cycle 103** (`w2-kernels`):
  `docs/RESEARCH-pd-vs-hvcc-kernels.md`, every cause judge-confirmed by fresh probes (j103a-g).
- **Phase 4b step 2: report-only `ci/run.sh pdref` over the sweep corpus, N pd renders — DONE cycle 103** (`w1-pdref`): 219 rows,
  28 / 191 deterministic rows >= 90 dB vs Pd, 0 pd-unstable (`harness/evidence/pdref-cycle103/RESULTS.md`).
- **Phase 4b step 1: vanilla Pd via libpd as a third renderer (D27, D-OP6) — DONE cycle 102** (`w1-libpd`): libpd 0.56-5 in
  `pdlang-ci:c31`, `harness/pdref.py` report-only, 8 rows (judge-reproduced); first pd SNRs in `harness/evidence/libpd-cycle102/RESULTS.md`.
- **B8 (f) driver bin tests fail on a long scratch path — DONE cycle 102** (`w3-longpath`; judge's long-path `full` passed).
- **B-OP7 signal-table refusal text (`SIGNAL_TABLE_REFUSAL`, from `cycle101/w2-tabw`) — DONE cycle 102** (`w2-tabwref`): 4 objects, 7 sweep-err rows.
- **B-OP7 (d) `inlet~` / `outlet~` in sub-patches + two user abstractions — DONE cycle 101** (`w1-sublets`): five false "hvcc rejects
  it too" refusals now stop at true next blockers (verdicts unchanged, REFUSED); `graph`-closed canvases flatten at any depth.
- **B-OP7 `tabwrite~` on the run-time queue — BLOCKED cycle 101** (`w2-tabw`, unmerged): unobservable without a reader; quotes TW01-TW14
  and 7 hvcc probes on `cycle101/w2-tabw:harness/evidence/tabw-cycle101/`. Next step parked in B-OP7 (signal tables).
- **B-OP7 (e) part 2: the D3 flat read of a control-only `pd` sub-patch — DONE cycle 100** (`w1-d3`): flattened under `Compat::Hvcc`;
  FmPerc, Kick_Drum, FmDroneDelay MATCH; 18 rows inf, 2 of 874 driver files change parse, 0 compare-bin differences; judge probes j100a /
  j100b2 inf. Also closes B88 (c) (row d3c_h01; the p73d reproducer now matches hvcc, `judge-probes-cycle100/logs/p73d_b88c_sweep.log`).
- **B-OP7 the queue's `adc~` / `hsl` behind the `float` refusal — DONE cycle 100** (`w2-qin`): `adc~` at the queue class checks, IEM
  value-GUI receives kept, `delay`'s extra args; Encrypter, Harmonic_Sweep MATCH (45 of 69); quadsine stops at S5 (`throw~` beside a
  delay line in a signal sub-patch). 14 rows, 3 sweep-err rows; judge probe j100c (`adc~` + `line~`) inf.
- **B23 (cycle-32 negative-corpus header wrong about j19) — DONE judge 100**: erratum lines in `judge-probes-cycle32/disc/disc.txt`.
- **B-OP7 `pow~` (3 patches, their only blocker) — DONE cycle 99** (`w1-pow`): `llvm.pow.f32` = libm `powf` (bit-identical on glibc, emcc,
  wasi-libc), 27 rows (worst 171.85 dB, gcc folds constant exponents: B22 (b)), 4 judge probes inf; sawcv8stamp, sawcvstnoamp, Filtremolo MATCH.
- **B-OP7 (e) part 1 (FmPerc / Kick_Drum / Dustbowl "hvcc rejects it") — DONE cycle 99** (`w2-binsc`): none is a mixed inlet in hvcc's graph;
  true texts (a D3 flat read; an `@hv_obj` box, (k)); the `pdtree.rs` fix measured +3 MATCH in scratch.
- **M1 user documentation (install, usage, host linking, supported objects) — DONE cycle 98** (`w1-docs`): `docs/USER-GUIDE.md`,
  `docs/OBJECTS.md` (generated, `--check`), `examples/host-c/` native + wasm32 bit-identical with the harness ctx path, ARM link; the
  `example` leg of `full` runs every guide command (judge-reproduced, 37 checks). B57's long driver lines wrapped.
- **B-OP7 FMA-shape blockers (dead `snapshot~` / `*~`, identity `+~`) — DONE cycle 98** (`w2-fma`): hvcc's reduce replayed before
  fma planning; 4 library patches MATCH (37 of 69), 38 rows + 1 par row gated, 0 MISMATCH; master's missed fusion (fb06, j98c) fixed.
- **DevX parity floor + clang-style driver v0 (B57 driver part) — DONE cycle 97** (`w1-cli0`): 0 checks hvcc passes and pdlang fails
  (baseline 17), D108 (1) + (2) met (judge-reproduced, `harness/evidence/judge-probes-cycle97/`); `devx/reports/DEVX-c97.*`, `docs/CLI.md`.
- **B-OP7 host-parameter patches with a control -> signal edge — DONE cycle 97** (`w2-hpsig`): 3 of 4 edges lowered (`sig~` var,
  `lop~` inlet 0, `line` args), `delread~` time refused (B86 (b)); the 4 patches now stop at later blockers.
- **B15 (cascaded delay lines; root `s~` / `r~` / `throw~` / `catch~` beside delay lines) — DONE cycle 96** (`w2-delsr`): cascade gate
  lifted; delay-line writes run before every `__varwrite~f` (hvcc quotes VS01-VS22); 28 rows inf, Cloud_Delay and PD_Phaser MATCH (judge 96
  reproduced; probes j96b-c inf). Leftovers stay in B15 (Open).


- **B-OP6 batch 8 (control unops `abs` `sqrt` `exp` `log` `sin` `cos` `tan` `atan` `wrap` and any other hvcc ControlUnop) — DONE
  cycle 77** (cycle 77 ruling, `w2-forms8`): 259 forms, 182 MATCH / 53 refused / 0 MISMATCH / 24 hvcc rejects (15 heavy.lang-only
  names); 0 `full`; refused -> B78.
- **B-OP6 batch 11 (signal unary / conversion `exp~` `cos~` `mtof~` `ftom~` `dbtopow~` `dbtorms~` `powtodb~` `rmstodb~`) — DONE
  cycle 80** (cycle 80 ruling, `w2-forms11`): 166 forms, 94 MATCH (all inf), 62 refused, 2 MISMATCH (ARM vfma check only, audio inf ->
  B89), 8 hvcc rejects; 0 objects `full`; refused -> B78 BF-7 / BF-22 / BF-23.
