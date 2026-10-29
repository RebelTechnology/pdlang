# pdlang — Plan (MUTABLE; the judge revises this each cycle)

> Goals are fixed in `CHARTER.md`. This plan is *how* we pursue them and **will
> change** as we learn. Revised by the judge each cycle. Version it in the
> heading.

**Plan version:** 51 (judge, post-cycle-49)
**Current phase:** **Phase 3 — breadth.** Cycle 49 ACCEPTED (master `e463cd8` = merge of `cycle49/integration` `68c74b7`; master held only
the judge's own probe commit `d1d2db4` (evidence files, no code) beyond the integration base, so the merge was clean and no reconcile gate was
needed; PART 0 no-op — no `user-session-*` branch). `w1-abstractions2` landed B-OP3 **S6**: the cycle-48 branch merged on top of B50, user
abstractions loaded in hvcc's search order, `$0` / `$N` substituted, instances flattened in the front end; then several `loadbang`s in hvcc's
receiver priority order (`depth*1000 - instance`, deeper first, then instantiation order), `symbol <number>`, `$0` / `$N` print labels.
**pdlang passes 86 of hvcc's 108 `tests/test_control.py` run vectors** line-exact vs golden AND hvcc `HV_SIMD_NONE`, native + wasm, ARM link,
and gates the 5 expect vectors (91 of 108 gated). **44 signal objects + 68 control objects; 12 verbatim `tests/pd/signal` patches + 86 verbatim
control vectors, all gated.**
Gate: corpus 243 rows (gated leg 169.1 s at N=1), `sweep-err` 144, `sweep-neg` 17, `ctlvec-pdlang` 86 run vectors + 5 expect rows + 86 probes +
13 negatives + 19 long-render rows (211 rows), `cli_hygiene`, `pdtree_corpus` (quick; asserts Hvcc ≠ Pdparse = the 8 carriers), `model`
tier (delay + control + timed legs, 15 timed rows); non-gating `inexact=1` (`o3_neg_hi`, B40) / `nonfinite=11` (B30). The tree front end
(`pdtree::load_patch_file`, `Compat::Hvcc`, abstractions flattened) feeds ONE graph-walking lowering pass (`slice0::build_graph_module`) with TWO
state ABIs: `pdlang_render` (the oracle path) and the host-owned `pdlang_ctx_size` / `pdlang_init` / `pdlang_process` (`docs/STATE-ABI.md`), plus
the optional `pdlang_host_print` import; the control simulator / queue planner lives in `Project/src/control.rs`.
**Toolchain:** pinned container `ci/Dockerfile`, image `pdlang-ci:c30` = `sha256:de3392f0…cfb1` (LLVM 23.1.4 + `inkwell =0.11.0` `llvm23-1`, Rust
1.99.1, wasi-sdk 34.0, wasmtime 50.0.0, ARM GNU 15.2.1-1.1, gcc 13.3.0, Python 3.12.3 hvcc venv, emcc 6.0.13). `ci/run.sh` re-execs itself through
`ci/container.sh`.
**Oracles (C1, per target):** native = hvcc C built by gcc 13.3; wasm = hvcc C built by emcc 6.0.13 under wasmtime 50 (D54); ARM = emit +
hard-float link only (D16). Control vectors: hvcc's golden trace + hvcc `HV_SIMD_NONE` stdout, line-exact (long-render rows: hvcc native + emcc
only); expect rows: hvcc's own notification + a pdlang refusal naming the cause. **hvcc references are built ONCE per run (N=1, operator
2026-10-29)**; the judge runs one stability sweep (`ci/run.sh sweep --n 4 --emcc-n 2`) whenever a cycle changes the hvcc pin, the container or
the harness code that builds hvcc — last run cycle 42 (`nat_intra` / `em_intra` inf on 239/239); cycles 43–49 changed none of these.
**Judge cycle 49 re-proof (`harness/evidence/judge-probes-cycle49/RESULTS.md`):** `full` EXIT 0 on `68c74b7` (310 lib + 5 main tests, CLI hygiene
PASS, refs IDENTICAL, 243/243 in 169.1 s, sweep-err 144/144, ctlvec-pdlang 193 rows bad=0); `--compare-bin` vs `8f0a4a3` 2388/0, 852/0 + 12 emit
changes (the 2 retired rows × 6, 15 → 0), 336/0; rc scan over hvcc `tests/pd/**` 14 changes (all 15 → 0, = the worker's prediction); the 6 targets
+ the worker's 8 probes MATCH 7/7 + ARM, its 2 negatives rejected; FRESH j21 (two abstraction instances at one depth, text order against x order,
+ a deeper instance inside a `pd`) and j22 (`$1` print labels with a symbol and a number arg) MATCH all 7 columns + ARM first run. Folded tree:
ctlvec-pdlang 211 rows (see the cycle-49 ruling), `model` PASS. One stale runner self-test (`test_loadbang` asserted NOT supported since cycle 45)
was updated by the judge with the fold.
**Bench:** test-osc 1.1546 ns/sample (ratio 0.2295) — no emit change on the bench path.
**Next: cycle 50 (K=1, D100):** `w1-tables` — control tables (`table`, `#X array` graphs + `#A` contents, `tabread`, `tabwrite`) in the ctx state;
targets test_table, test_tabread, test_tabwrite, test_array, test_variable_args, test_tabwrite_hv_table, test_extern_table (≥ 4); test_poly /
test_list_store2 stretch. Signal-rate table objects stay refused.
Phase 2 stays CHARACTERIZED; IR opt / fast-math = Phase 4; DevX suite (clang-style CLI/diagnostics, D57, B57) = Phase 4; `expr` family Phase 5 (D26).
Open risks **R15** (target-libm transcendentals — host glibc folding: 0 `%g`-visible differences on 86 vectors + all probes; `fmaxf(-0,+0)` refused
(B41); ARM newlib agreement unmeasured; B40 Nyquist `(int)` overflow), **R19** (scratch isolation — per-worker scratch rule held in cycles 45–49;
B44 durable fix still open), **R26** (control layer — LOWERED cycles 35–49 up to abstractions / `$N` / loadbang order; tables (cycle 50) / GUI
atoms / signal↔control / host input open (B19, B39, B49, B52–B58, B-OP3 S5)).
APPROVALS queue EMPTY. No open operator request.
**Last updated:** 2026-10-29 (cycle 49 judge ruling, Plan v51)

*(Cycle-48 header summary (Plan v50) is in PROGRESS.md "Cycle 48 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-47 header summary (Plan v49) is in PROGRESS.md "Cycle 47 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-46 header summary (Plan v48) is in PROGRESS.md "Cycle 46 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-45 header summary (Plan v47) is in PROGRESS.md "Cycle 45 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-44 header summary (Plan v46) is in PROGRESS.md "Cycle 44 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-43 header summary (Plan v45) is in PROGRESS.md "Cycle 43 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-42 header summary (Plan v44) is in PROGRESS.md "Cycle 42 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-41 header summary (Plan v43) is in PROGRESS.md "Cycle 41 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-40 header summary (Plan v42) is in PROGRESS.md "Cycle 40 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-39 header summary (Plan v41) is in PROGRESS.md "Cycle 39 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-38 header summary (Plan v40) is in PROGRESS.md "Cycle 38 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-37 header summary (Plan v39) is in PROGRESS.md "Cycle 37 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*
*(Cycle-36 header summary (Plan v38) is in PROGRESS.md "Cycle 36 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-35 header summary (Plan v37) is in PROGRESS.md "Cycle 35 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-34 header summary (Plan v36) is in PROGRESS.md "Cycle 34 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-33 header summary (Plan v35) is in PROGRESS.md "Cycle 33 - JUDGE ruling" / PROGRESS-ARCHIVE.md; superseded here.)*

*(Cycle-32 header summary (Plan v34) is in PROGRESS.md "Cycle 32 - JUDGE ruling"; superseded here.)*

*(Cycle-31 header summary (Plan v33) is in PROGRESS.md "Cycle 31 - JUDGE ruling"; superseded here.)*
*(Cycle-30 header summary (Plan v32) is in PROGRESS.md "Cycle 30 - JUDGE ruling"; superseded here.)*
*(Cycle-29 header summary (Plan v31) is in PROGRESS-ARCHIVE / PROGRESS.md "Cycle 29 - JUDGE ruling"; superseded here.)*

> **Decision D40 (judge, cycle 15):** with the elementary SignalMath binop family complete
> (`*~`/`+~`/`-~`/`/~`/`max~`/`min~`), the natural next step in hvcc dependency order is the **`clip~`
> abstraction** — the first composite whose only remaining prerequisite (both `max~` and `min~`) is now
> met. hvcc's `clip~` is NOT a primitive: it is a Pd sub-canvas abstraction (`clip~.pd` in hvcc's
> `libs/`) whose body is `[inlet~] → [max~ $1] → [min~ $2] → [outlet~]` with creation-arg substitution
> (`clip~ -0.7 1.1` → `$1`=−0.7 lower bound via `max~`, `$2`=1.1 upper bound via `min~`; hvcc defaults
> lower=0 upper=1 when args are absent). So lowering `clip~` needs THREE pieces of abstraction machinery
> the parser does not yet have: (1) loading/expanding a sub-canvas abstraction referenced by object name,
> (2) `$N` creation-arg substitution into the sub-patch, (3) inlet~/outlet~ pass-through wiring that
> splices the sub-patch's signal graph into the parent at the `clip~` node's inlets/outlets. This is a
> GENUINE new capability (the first abstraction, the first `$N`, the first sub-canvas), larger than one
> binop arm — so cycle 16 (K=1) takes the SMALLEST honest first step and MUST NOT try to do all of it at
> once. **Chosen cycle-16 scope: lower `clip~ <lo> <hi>` by EXPANDING it in the graph-walk to its known
> `max~ $1 → min~ $2` form** — i.e. treat `clip~` as a recognised COMPOSITE object that the pass rewrites
> into the already-proven `max~`/`min~` chain with the two creation args bound to lower/upper (defaults
> 0/1), WITHOUT yet building a general sub-canvas/abstraction loader. This reuses cycle-15's `max~`/`min~`
> arms directly, proves the composite end-to-end against hvcc's `test-clip.pd` (`sig~ 2 → clip~ -0.7 1.1`,
> which clamps the constant 2 to 1.1 — a DC-level check; add an osc~-driven `clip~` patch for a signal
> that actually exercises both bounds), and defers the general abstraction/`$N`/inlet-outlet loader to a
> later cycle once this composite is proven. The worker MUST verify hvcc's actual `clip~.pd` expansion
> (read `libs/pd/clip~.pd` or the hvcc-generated graph) and MATCH the bound order and defaults exactly
> (C1) — do NOT guess which arg is lower vs upper. hvcc's `clip~`: `max~ $1` clamps the LOWER bound first,
> then `min~ $2` the UPPER — so `clip(x,lo,hi) = min(max(x,lo),hi)`; VERIFY this against the real patch.
> If expanding `clip~` as a hardcoded composite proves to need the general sub-canvas loader even for this
> one object (e.g. the parser cannot represent the two-arg form without `$N` handling), STOP and report —
> the honest deliverable is then the smallest piece of the loader that lowers `test-clip.pd`, with the
> parity gate green. ALL anchors (`test-osc.pd`, `*~`×2, `+~`×2, `-~`, `/~`, `sig~`×2, `max~`×2, `min~`×2)
> MUST stay green + byte-identical. **Do NOT** add any object beyond `clip~` (no filters/table/delay/
> `line~`/`adc~`), build a GENERAL abstraction loader (only the `clip~`-specific composite expansion this
> cycle), touch `expr` (Phase 5, D26), make any Phase-4 move (IR opt/fast-math/LLVM bump/libpd, D27/D28),
> or edit `ci/run.sh`/`harness/*.sh` (propose, don't edit — D14/D18). If `clip~` genuinely needs a
> `pdparse.rs` change (e.g. to carry both creation args on the node), that IS plausibly in scope this time
> (unlike pure `#X obj` recognition) — but keep it minimal and STOP+propose if it grows. K=1 (serial).

> **Decision D39 (judge, cycle 14):** the elementary +/−/×/÷ SignalMath arithmetic family is
> complete and `sig~` has proven the unified graph-walk handles a non-binop constant source. Cycle 15
> adds the two remaining elementary SignalMath binops **`max~` and `min~`** through the SAME
> `build_module_from_graph` pass. These are deliberately NOT "more arithmetic" (which D38 said has no
> value): `max~`/`min~` introduce a genuinely NEW lowering KIND — a comparison-based min/max. The
> precise-parity point (C1): hvcc maps `max~`/`min~` → `SignalMath` "max"/"min" (`PdBinopObject.py`),
> and the harness compiles the `HV_SIMD_NONE` path where `__hv_max_f`/`__hv_min_f` are scalar
> `fmaxf`/`fminf` (`HvUtils.h`: `hv_max_f(a,b)=fmaxf`, `hv_min_f(a,b)=fminf`). The LLVM equivalent of
> `fmaxf`/`fminf` is **`llvm.maxnum.f32` / `llvm.minnum.f32`** (which return the non-NaN operand when
> one is NaN, exactly like `fmaxf`/`fminf`), NOT a naive `%c = fcmp ogt; select` (which differs on NaN
> and on signed zero). The worker MUST use the intrinsic (or whatever pdlang's inkwell exposes that is
> bit-equal to `fmaxf`/`fminf`), verify it against what hvcc emits, and prove it — do NOT invent a
> compare-select hvcc does not have. Each reuses the shared `resolve_binop_right` (two-signal +
> signal×scalar), adds NO new DSP kernel, 0 fast-math. Grouped because they are the identical
> mechanical pattern, share `slice0.rs` + one operand-resolution path (two writers on one file → not
> disjoint, so K=1 serial, both arms in one worker — exactly like cycle 13's `-~`/`/~`), and together
> they finish the SignalMath binop family AND unlock the `clip~` abstraction (hvcc `clip~.pd` =
> `min~ $2` → `max~ $1`, defaults lower=0/upper=1), the natural next composite once both exist. Prove
> each parser-driven on a real two-signal `osc~ a max~ osc~ b → dac~` / `osc~ a min~ osc~ b → dac~`
> patch (plus a scalar `max~ <k>` / `min~ <k>` form if a clean hvcc vector/patch exists), clustered
> against hvcc's render of the SAME patch (native+wasm, ≥90 dB). ALL anchors (`test-osc.pd`, both
> `*~`, both `+~`, `-~`, `/~`, `sig~ → dac~`, sig~-into-binop) MUST stay green + byte-identical. **Do
> NOT** expand the `clip~` abstraction this cycle (that needs sub-canvas `$N`/inlet/outlet handling —
> a separate step once `max~`/`min~` exist), add any object beyond `max~`/`min~`, touch `expr`
> (Phase 5, D26), make any Phase-4 move (IR opt/fast-math/LLVM bump/libpd, D27/D28), or edit
> `ci/run.sh`/`harness/*.sh` (propose, don't edit — D14/D18). `pdparse.rs` already recognises any
> `#X obj <class>`, so no parser change is expected; STOP and propose if one is needed. K=1 (serial).

**Plan version:** 13 (judge, post-cycle-11)
**Current phase:** **Phase 3 — breadth OPEN; codegen now a single graph-walking pass.** The
native Pd patch parser (`Project/src/pdparse.rs`, cycle 8) with correct mixed-node indexing
(cycle 9) drives a SINGLE graph-walking lowering pass (`slice0::build_module_from_graph`,
cycle 11) that lowers the three proven objects (`osc~`, `*~`, `dac~`) from one path over the
parsed nodes+edges — the two cycle-10 standalone builders are collapsed and DELETED. The
two-signal `*~` (`osc~ * osc~`) now works (judge-reproduced inf dB native+wasm vs hvcc).
`test-osc.pd` IR stays byte-identical (C2). Phase 2 stays CHARACTERIZED (perf measured not
maximized; D28); real IR optimization + LLVM-15 bump remain Phase 4. APPROVALS queue EMPTY.
**Last updated:** 2026-10-27 (cycle 11 judge ruling, Plan v13)

**Plan version:** 15 (judge, post-cycle-13)
**Current phase:** **Phase 3 — breadth OPEN; the elementary +/−/×/÷ arithmetic family is now COMPLETE.** The
native Pd patch parser (`Project/src/pdparse.rs`, cycle 8) with correct mixed-node indexing
(cycle 9) drives a SINGLE graph-walking lowering pass (`slice0::build_module_from_graph`,
cycle 11) that lowers the proven objects from one path over the parsed nodes+edges. Breadth has
grown one binop per cycle through that pass: `*~` (cycle 10, consolidated cycle 11), `+~`
(cycle 12), and now **`-~` (plain `fsub`) + `/~` (plain `fdiv`, cycle 13)** — each a dispatch arm
reusing the shared `resolve_binop_right`, no new kernel, 0 fast-math (C2). The one non-mechanical
point this cycle was `/~` divide-by-zero: hvcc forces `(d!=0)?q:0`, so pdlang matches it with
`fcmp oeq + select` (C1, match-hvcc not an invented guard; judge-reproduced in IR + inf dB on the
zero-crossing two-signal patch). All two-signal forms cluster with hvcc (judge-reproduced inf dB
native+wasm). `test-osc.pd` IR stays byte-identical (C2). **Next: the family is done — cycle 14
should move OFF arithmetic to the next in-scope object in dependency order (D38; candidate: `sig~`
constant→signal, the simplest non-arithmetic signal source, or a control→signal bridge), still one
object through the same pass.** Phase 2 stays CHARACTERIZED (perf measured not maximized; D28);
real IR optimization + LLVM-15 bump remain Phase 4; `expr~`/`fexpr~` remain Phase 5 (D26).
APPROVALS queue EMPTY.
**Last updated:** 2026-10-27 (cycle 13 judge ruling, Plan v15)

> **Decision D38 (judge, cycle 13):** the elementary SignalMath arithmetic family
> (`*~`/`+~`/`-~`/`/~`) is complete and proven general through the single graph-walk pass. The
> near-free "one dispatch arm per binop" pattern has now run four times with zero new
> infrastructure, so it is validated — there is no value in more arithmetic. Cycle 14 moves to the
> next in-scope object in hvcc dependency order. **Chosen for cycle 14: `sig~` (constant → signal)**
> — the simplest non-arithmetic signal object (a `SignalVar`: emit a constant float per sample, no
> second operand, no kernel), which exercises a NEW shape in the pass (a source node with a creation
> arg and no signal inlet, feeding a binop or dac~) rather than another binop arm. This keeps the
> one-object-per-cycle discipline (D14) while deliberately testing the pass on a non-binop node. If
> the engineer finds `sig~` needs a parser change (it should not — `#X obj sig~ <k>` already parses
> as a `NodeKind::Object` with its arg), STOP and propose it. Still no expr (Phase 5), no Phase-4
> move, no object beyond `sig~`.


**Current phase:** **Phase 3 — breadth OPEN; one graph-walking pass, growing object-by-object.** The
native Pd patch parser (`Project/src/pdparse.rs`, cycle 8) with correct mixed-node indexing
(cycle 9) drives a SINGLE graph-walking lowering pass (`slice0::build_module_from_graph`,
cycle 11) that lowers the proven objects from one path over the parsed nodes+edges. Breadth
now grows one object per cycle through that pass: `*~` (cycle 10, consolidated cycle 11) and
now **`+~` (signal add, cycle 12)** — each a dispatch arm reusing a plain binop (`fmul`/`fadd`),
no new kernel, 0 fast-math (C2). Two-signal forms (`osc~ * osc~`, `osc~ + osc~`) cluster with
hvcc (judge-reproduced inf dB native+wasm). `test-osc.pd` IR stays byte-identical (C2). Phase 2
stays CHARACTERIZED (perf measured not maximized; D28); real IR optimization + LLVM-15 bump
remain Phase 4. APPROVALS queue EMPTY.
**Last updated:** 2026-10-27 (cycle 12 judge ruling, Plan v14)

> **Cycle-12 status (judge):** ACCEPT. **The cycle-11 consolidation pays off: `+~` (signal
> add) lands as a single near-free dispatch arm in the unified graph-walk pass, and its
> two-signal form clusters with hvcc — breadth now grows one binop at a time with zero new
> infrastructure.** Sole worker `w1-add-breadth` (K=1); I independently verified every claim
> on the integration tree, NOT trusting the worker or collector:
> - **PART 0 (D32):** `session` == `master` (`13cfac3`), 0 unique commits each way → `git
>   merge --ff-only session` a no-op; master did not diverge. The worker branched off
>   `13cfac3` (the cycle-11 judge authoring commit, which carries accepted tip `33cd63d` as
>   an ancestor) — clean lineage, master an ancestor of `cycle12/integration`.
> - **Full gate — judge-reproduced EXIT 0** on `cycle12/integration` (fresh `env -i` shell):
>   `cargo test` **26/26** (21 prior + 5 new: `add_emits_fadd_through_graph_walk`,
>   `two_signal_add_differs_from_scalar`, `add_differs_from_mul`, `add_scalar_is_live_in_codegen`,
>   `add_with_no_second_operand_is_error`; `slice0_has_no_fast_math` + `graph_walk_has_no_fast_math`
>   present + green), parity native **inf dB** + wasm **inf dB** (`test-osc.pd`, thr 90).
> - **`+~` is a DISPATCH ARM, not a new builder (the key structural bar).** The `master..integration`
>   `Project/` diff is `slice0.rs` only: a `Signal::Add` enum variant + a `build_float_add` (plain
>   `fadd float`, 0 fast-math) mirroring `Mul`/`build_float_mul`, the `"+~"` object-class arm,
>   and operand resolution factored into a shared `resolve_binop_right` (`MulRight`→`BinRight`).
>   NO new kernel, NO new builder, NO PassManager/`opt`/LLVM-bump, NO `pdparse.rs` change, NO
>   `lib.rs`/`main.rs` change needed (the generic `render-emit-mul` entry already routes `+~`).
> - **`+~` clusters with hvcc, judge-reproduced on patches I wrote myself.** I wrote the scalar
>   `osc~ 440 → +~ 0.5 → dac~` AND two-signal `osc~ 440 + osc~ 110 → dac~` patches, emitted each
>   through the graph-walk (`render-emit-mul`), linked with the shim, and clustered against
>   hvcc's render of the SAME patch → **inf dB native (and wasm via the gate path), PASS**, len
>   96000==96000. The two-signal add is `%add = fadd float %s2, %s218` — sum of TWO oscillator
>   SSA values (two phase accumulators) — NOT a scalar in disguise; the scalar form is
>   `%add = fadd float %s2, 5.0e-01`. **Class-driven dispatch proven:** a same-topology `*~`
>   patch emits `fmul float %s2, %s218` and the `+~` patch emits `fadd` with zero
>   `fmul`-of-two-signals — the op is chosen from the parsed class, not hardcoded.
> - **Discrimination proven:** a perturbed two-signal `+~` (second osc~ **111** vs hvcc's
>   original **110**) clusters at **−0.00 dB SUB-THRESHOLD**; hvcc renders the two-signal `+~`
>   patch self-consistently (intra-cluster inf dB over 6 pairs), so the inf on the correct
>   patch is genuine bit-equality vs hvcc, not pdlang-vs-itself.
> - **Both `*~` patches still cluster (judge-reproduced):** scalar `osc~ 440 → *~ 0.5 → dac~`
>   and two-signal `osc~ 440 × osc~ 110 → dac~` each inf dB native through the SAME unified pass.
> - **IR byte-identical (C2):** I emitted `test-osc.pd` native AND wasm IR myself → **byte-identical**
>   (full `diff` empty, incl. ModuleID) to the committed cycle-8/9/10/11 references, 0 fast-math.
>   Adding the `+~` arm perturbed nothing on the osc~/dac~ path.
> - **Ownership/scope clean (D14/D22):** worker commit `f38cd71` touched only its owned files
>   (`slice0.rs` + `harness/evidence/add-breadth-cycle12-native.txt`) + its committed fragment;
>   NO shared file, NO gate edit (`ci/run.sh`/`harness/*.sh` untouched), NO object beyond `+~`,
>   NO expr, NO Phase-4 move.
>
> **C6 — process bar MET (cycle-8/10 lapse did NOT recur, as in cycle 11).** The fragment
> `progress/fragments/w1-add-breadth.md` WAS committed on the worker branch (`f38cd71`, author
> `Martin Klang <martin@rebeltech.org>`), not left untracked. The worker shipped BOTH the
> required two-signal form AND the optional scalar `+~ <k>` form (hvcc had a clean vector),
> exceeding the bar, and reported honest, fully-reproduced numbers. One cosmetic note, not a
> defect: the worker's discrimination number (osc~ 111) reads `−0.00 dB`, which I reproduced
> exactly — it is still sub-threshold (the oracle discriminates); only the cycle-11 `*~` perturb
> happened to read `−3.01 dB`, a different patch, so no contradiction.
>
> **MERGE TO MASTER (D21/D22/D32).** ACCEPT ⇒ master (`13cfac3`) was an ancestor of integration
> (no divergence) → clean `--no-ff` merge → **master `78f475c`**; re-ran the full gate on
> master post-merge (exit 0, native+wasm inf dB, 26/26). Fast-forwarded `session` onto new
> master (0 unique commits → clean ff); central worktree left on master. Pruned the cycle-12
> worktree + deleted merged `cycle12/{w1-add-breadth,integration}` (git worktree only, C3); no
> force-push (D9/C5). Only `master` + `session` remain.
>
> **Per-goal movement:** **G1/G3 — a SECOND breadth object** (`+~`) now parses+lowers+clusters
> with hvcc, and the cycle-11 consolidation is validated as general (the new object cost one
> dispatch arm + shared operand resolution, exactly the "nearly free" property it promised).
> Four signal objects now verified (`osc~`/`dac~`/`*~`/`+~`). **G1/G2 HELD** (test-osc.pd
> native+wasm inf dB; IR byte-identical). **G4 — no movement** (test-osc.pd emit byte-identical
> → BENCH "no emit change"; `+~` parity-verified but not timed, D19). **G5 — the D21/D32
> invariant ran a SEVENTH cycle cleanly; the C6 fragment-commit bar held a second time.**
>
> **Charter-constraint check (C1–C6): no violations.** C1 unchanged. C2 intact (0 fast-math on
> every emitted path, both guards green, test-osc.pd IR byte-identical — reproduced). C3 git
> worktrees only. C5 no force-push. C6 exemplary. **Verdict: ACCEPT, merged to master.**
>
> **CYCLE-13 FOCUS (authored by the cycle-12 judge).** With two signal binops (`*~`, `+~`)
> proven through the unified pass, breadth continues at the smallest honest increment: add the
> remaining elementary SignalMath binops **`-~` (signal subtract) and `/~` (signal divide)** —
> the last two siblings of `*~`/`+~`, lowered through the SAME `build_module_from_graph` pass by
> reusing plain `fsub` / `fdiv` (NO new DSP kernel, 0 fast-math, C2), two signal inlets +
> signal×scalar, inlets wired from parsed edges exactly like `*~`/`+~`. These two are grouped
> because they are the same mechanical pattern the cycle-12 arm just proved general (a new
> dispatch arm + the shared `resolve_binop_right`), finishing the four-operation arithmetic
> family in one honest step; a divide must guard/document its divisor-zero behaviour to
> MATCH hvcc's (verify what hvcc emits — do not invent a guard hvcc does not have, C1). Prove
> each parser-driven on a real two-signal `osc~ a - osc~ b → dac~` / `osc~ a / osc~ b → dac~`
> patch (and a scalar `-~ <k>` / `/~ <k>` form if a clean hvcc vector/patch exists), clustered
> against hvcc's render of the SAME patch (native+wasm, ≥90 dB). ALL proven patches
> (`test-osc.pd`, both `*~`, both `+~`) MUST stay green + byte-identical. **Do NOT** add any
> object beyond `-~`/`/~`, touch `expr` (Phase 5, D26), make any Phase-4 move (IR opt/fast-math/
> LLVM bump/libpd, D27/D28), or edit `ci/run.sh`/`harness/*.sh` (propose, don't edit — D14/D18).
> `pdparse.rs` already recognises any `#X obj <class>`, so no parser change is expected; STOP and
> propose if one is needed. K decision: still ONE dependent chain through one file (`slice0.rs`)
> — `-~` and `/~` share the same operand-resolution code and would be two writers on the same
> file, so **K=1 (serial)**, both arms in one worker. See Task 13.1 + D37.

> **Cycle-11 status (judge):** ACCEPT.
> graph-walking lowering pass now lowers `osc~`/`*~`/`dac~` from a single path driven by the
> parsed nodes+edges, and the two-signal `*~` form it unlocks clusters with hvcc.** Sole
> worker `w1-graph-codegen` (K=1); I independently verified every claim on the integration
> tree AND master post-merge, NOT trusting the worker or collector:
> - **PART 0 (D32):** `session` == `master` (`695d58e`), 0 unique commits → `git merge
>   --ff-only session` a no-op. Master did not diverge. (Base nuance: the worker branched off
>   `695d58e` = the cycle-10 judge authoring commit rather than the FANOUT-stated `8a7f974`;
>   `8a7f974` is an ancestor of `695d58e`, so integration carries full cycle-10 history —
>   clean, flagged by the collector, confirmed harmless.)
> - **Full gate — judge-reproduced EXIT 0** on `cycle11/integration` and again on master
>   post-merge (`33cd63d`): `cargo test` **21/21** (incl. `slice0_has_no_fast_math`,
>   `graph_walk_has_no_fast_math`, `two_signal_differs_from_scalar`), native inf dB + wasm
>   inf dB (test-osc.pd, thr 90).
> - **ONE pass, second builder DELETED (key structural bar):** `grep` for
>   `build_mul_module_from_chain`/`build_mul_module_from_text`/`mul_chain_from_patch`/
>   `MulChain` → **0 hits** (judge-reproduced); `build_module_from_graph` + `eval_node`
>   present. One codegen path, not two.
> - **Two-signal `*~` is REAL and genuinely two signals, judge-reproduced:** I wrote the NEW
>   `osc~ 440 × osc~ 110 → dac~` patch myself, emitted it via the graph-walk, linked with the
>   existing shim, clustered against hvcc's render of the SAME patch → **inf dB native+wasm,
>   PASS**, len 96000==96000. The multiply is `%mul = fmul float %s2, %s218` (product of TWO
>   oscillator SSA values; two phase accumulators 440 + 110) — NOT a scalar in disguise.
>   **Discrimination proven:** a perturbed two-signal pdlang (osc~ **111**) clusters at
>   **−3.01 dB SUB-THRESHOLD** against hvcc's render of the original (osc~ 110), and hvcc
>   compiles the two-signal patch self-consistently, so the inf is genuine bit-equality, not
>   pdlang-vs-itself. The scalar-`*~` patch still clusters inf dB through the SAME pass.
> - **IR byte-identical (C2):** I emitted `test-osc.pd` native AND wasm IR myself →
>   **byte-identical** to the committed cycle-8/9/10 references (0 fast-math). The graph-walk
>   reproduces the hand-built osc~/dac~ emission order exactly for this patch.
> - **Ownership/scope clean (D14/D22):** worker commit `a09a981` touched only its owned files
>   (`slice0.rs`/`lib.rs`/`main.rs` + the cycle-11 evidence); `pdparse.rs` unchanged; NO
>   shared file, NO gate edit, NO new object CLASS (grep for `+~`/`-~`/`/~`/`sig~`/filters in
>   the diff → NONE; the only fast-math token is inside the `graph_walk_has_no_fast_math`
>   guard's own assert list), NO expr, NO Phase-4 move.
>
> **C6 — process bar MET (cycle-8/10 lapse did NOT recur).** The fragment
> `progress/fragments/w1-graph-codegen.md` WAS committed on the worker branch (`a09a981`),
> not left untracked. The worker also honestly recorded a mid-cycle NOT-DONE and its fix: the
> first draft advanced a shared oscillator's phase twice per sample (both `*~` at −3.01 dB
> sub-threshold → 2× frequency); diagnosed + fixed with per-sample node memoisation
> (`eval_node` cache) so each node lowers once per sample and is shared by all consumers
> (correct Pd dataflow). Reported, not hidden — C6 exemplary.
>
> **MERGE TO MASTER (D21/D22/D32).** ACCEPT ⇒ master was an ancestor of integration (no
> divergence) → clean `--no-ff` merge → **master `33cd63d`**; re-ran full gate on master
> (exit 0, native+wasm inf dB, 21/21). Fast-forwarded `session` onto new master (0 unique
> commits → clean ff `695d58e → 33cd63d`); central worktree left on master. Pruned the
> cycle-11 worktree + deleted merged `cycle11/{w1-graph-codegen,integration}` (git worktree
> only, C3); no force-push (D9/C5). Only `master` + `session` remain.
>
> **Per-goal movement:** **G3 — codegen STRUCTURE matured** (one parse-driven graph walk, not
> per-chain builders; each future object plugs into one path — the honest prerequisite the
> cycle-10 worker named). **G1/G3 — a new capability** (two-signal `*~` clusters with hvcc;
> a hard error in cycle 10). Still three object classes — no new breadth, by design. **G1/G2
> HELD** (test-osc.pd native+wasm inf dB; IR byte-identical). **G4 — no movement**
> (test-osc.pd emit byte-identical → BENCH "no emit change"; two-signal `*~` parity-verified
> but not timed, D19). **G5 — the D21/D32 invariant ran a SIXTH cycle cleanly; the C6
> fragment-commit bar held this time.**
>
> **Charter-constraint check (C1–C6): no violations.** C1 unchanged. C2 intact (0 fast-math
> every emitted path, both guards green, test-osc.pd IR byte-identical — reproduced). C3 git
> worktrees only. C5 no force-push. C6 exemplary. **Verdict: ACCEPT, merged to master
> `33cd63d`.**
>
> **CYCLE-12 FOCUS (authored by the cycle-11 judge).** With one graph-walking pass in place
> and the two-signal `*~` proven, breadth widens by ONE object at the smallest honest
> increment: add **`+~` (signal add)** — the sibling of `*~`, lowered through the SAME
> `build_module_from_graph` pass by reusing a plain `fadd` (NO new DSP kernel, 0 fast-math,
> C2). Prove it parser-driven on a real two-signal `osc~ a + osc~ b → dac~` patch (and, if a
> clean hvcc vector exists, a scalar `+~ <k>` form too), clustered against hvcc's render of
> the SAME patch (native+wasm, ≥90 dB). `+~` is chosen because it exercises the brand-new
> two-signal lowering path on a second binop with ZERO new infrastructure — if the graph walk
> is truly general, `+~` is nearly free, exactly the property cycle 11 was built to deliver.
> Both proven patches (`test-osc.pd` AND the `*~` patches) MUST stay green + byte-identical.
> **Do NOT** add any object beyond `+~`, touch `expr` (Phase 5, D26), make any Phase-4 move
> (IR opt/fast-math/LLVM bump, libpd, D27/D28), or edit `ci/run.sh`/`harness/*.sh` (propose,
> don't edit — D14/D18). See Task 12.1 + D36.

> **Cycle-10 status (judge):** ACCEPT. **The first breadth object is landed: `*~`
> (signal multiply) lowers parser-driven on a real `osc~ → *~ → dac~` patch and clusters
> with hvcc — breadth has begun, one object against hvcc at a time.** Sole worker
> `w1-mul-breadth` (K=1); I independently verified every claim on the integration tree,
> NOT trusting the worker or collector:
> - **PART 0 (D32):** `session` == `master` (`da25146`), 0 unique commits → ff-only merge
>   was a no-op. Master did not diverge during the cycle.
> - **Full gate — judge-reproduced EXIT 0** on `cycle10/integration` and again on master
>   post-merge: fmt+clippy clean, `cargo test` **19/19** (13 prior + 6 new `*~` tests),
>   native inf dB + wasm inf dB (test-osc.pd, thr 90).
> - **The `*~` cluster is REAL (the key bar), judge-reproduced:** I rebuilt pdlang, emitted
>   the `*~` module myself (`render-emit-mul`), linked it with the existing shim, and ran
>   the oracle against hvcc's render of the SAME `osc~ 440 → *~ 0.5 → dac~` patch →
>   **inf dB, PASS**, len 96000==96000. Discrimination proven: a perturbed `*~ 0.501`
>   module clusters at **53.98 dB (SUB-THRESHOLD)** — so the inf is genuine bit-equality,
>   the parsed scalar is LIVE in codegen, and the oracle discriminates. hvcc compiles the
>   hand-written patch, so it is a valid reference (no clean hvcc `osc~→*~→dac~` vector
>   exists; worker stated this honestly).
> - **`*~` lowering is honest (C2/no new kernel):** my emitted `*~` IR has 0 fast-math
>   (`grep` NONE), the multiply is `%mul = fmul float %s2, 5.000000e-01` (scalar 0.5 from
>   parse) reusing the EXISTING plain `fmul`, and both dac~ inlets receive `%mul` — matches
>   the patch wiring. No new DSP kernel.
> - **IR byte-identical (C2):** I emitted `test-osc.pd` native AND wasm IR myself —
>   **byte-identical** to the committed cycle-8/9 references. The osc~/dac~ path is a
>   separate, untouched builder. `slice0_has_no_fast_math` + `test_osc_ir_unchanged_by_mul_addition` green.
> - **Ownership/scope clean (D14/D22):** worker commit `9d68ecd` touched only its owned
>   files (`slice0.rs`/`lib.rs`/`main.rs` + the `*~` evidence); `pdparse.rs` legitimately
>   unchanged (the parser already recognised `*~`); NO shared file, NO gate edit, NO object
>   beyond `*~`, NO expr, NO Phase-4 move (no fast-math/opt/LLVM bump/libpd).
>
> **ONE C6 PROCESS NOTE (recorded, not merge-blocking).** The worker's fragment
> `progress/fragments/w1-mul-breadth.md` was **never committed on its branch** — it exists
> only as an untracked file in the central worktree (the worker wrote it to the central
> path instead of committing it in its own worktree). The content is thorough and honest
> (real gate tail, real SNRs, honest scope self-assessment — I read it), so the SUBSTANCE
> of the DoD fragment bullet is present; the PROCESS bullet (commit the fragment in the
> worktree) was not followed. This is the same class of lapse as cycle 8. I preserve the
> content by committing it in this judge authoring commit (it is durable proof, like the
> evidence file). Recorded for the loop; accepted because the engineering is real, honest,
> and fully reproduced.
>
> **MERGE TO MASTER (D21/D22/D32).** ACCEPT ⇒ master was an ancestor of integration (no
> divergence) → clean `--no-ff` merge → **master `8a7f974`**; re-ran full gate on master
> (exit 0, native+wasm inf dB). Rebased `session` onto new master (0 unique commits →
> clean ff `da25146 → 8a7f974`); central worktree left on master. Pruning the cycle-10
> worktree + merged branches (git worktree only, C3); no force-push (D9/C5).
>
> **Per-goal movement:** **G1/G3 — FIRST BREADTH OBJECT** (`*~`): a new signal object now
> parses+lowers+clusters with hvcc, beyond the opening slice — the first real object-coverage
> move. Still narrow (scalar-arg form, one topology, a second standalone builder — honestly
> reported). **G1/G2 HELD** (test-osc.pd native+wasm inf dB; IR byte-identical). **G4 — no
> movement** (test-osc.pd emit byte-identical → BENCH "no emit change"; `*~` reuses the plain
> `fmul`, not timed this cycle, D19). **G5 — the D21/D32 reconcile→merge→rebase invariant
> ran a FIFTH cycle cleanly.**
>
> **Charter-constraint check (C1–C6): no violations; one worker C6 process lapse recorded.**
> C1 oracle unchanged. C2 intact (0 fast-math in both osc~ and `*~` IR, guard green, IR
> byte-identical — reproduced). C3 git worktrees only. C5 no force-push. C6: the engineering
> is honest and every claim reproduced; the fragment-not-committed lapse is flagged, not
> hidden. **Verdict: ACCEPT, merged to master `8a7f974`.**
>
> **CYCLE-11 FOCUS (authored by the cycle-10 judge).** `*~` landed but as a SECOND
> standalone builder (`build_mul_module_from_chain`) parallel to the osc~/dac~ builder,
> walking only the fixed `osc~ → *~ <scalar> → dac~` chain — the worker flagged this as
> technical debt, and it is: every new object would otherwise need its own bespoke builder,
> and the two-signal `*~` form is unreachable. So BEFORE adding more objects, cycle 11
> (K=1) GENERALISES the codegen to a single **graph-walking lowering pass** that lowers the
> three already-proven objects (`osc~`, `*~`, `dac~`) from ONE path driven by the parsed
> nodes+edges — collapsing the two builders into one, and making the two-signal `*~`
> (`osc~ * osc~`) form work as a natural consequence. Both proven patches (`test-osc.pd`
> AND the `osc~→*~→dac~` scalar patch) MUST stay green and byte-identical, and a NEW
> `osc~ * osc~ → dac~` two-signal patch MUST cluster with hvcc. This is still
> vertical-slice-first (no new object class; it consolidates what is proven and removes the
> per-object-builder landmine before breadth widens) and it is the honest prerequisite the
> worker itself named. If the graph-walk proves larger than one cycle, the honest deliverable
> is the two builders collapsed into one for the current three objects with all patches green
> — the two-signal `*~` can follow. **Do NOT** add a new object class (`+~`/`-~`/filters/etc.),
> touch `expr` (Phase 5, D26), or make any Phase-4 move (IR opt/fast-math/LLVM bump, libpd).
> See Task 11.1 + D35.

> **Cycle-9 status (judge):** ACCEPT. **The parser's node-index correctness landmine is
> removed before any breadth — the index now follows Pd's real rule (every node-creating
> record advances the ordinal), proven non-trivially.** Sole worker `w1-parser-index`
> (K=1); I independently verified every claim on the reconciled tree, NOT trusting the
> worker or collector:
> - **Reconcile (D21/D32):** `cycle9/integration` lacked master's operator commits
>   D31/D32/D33; I merged master → integration, resolving the ONLY conflict (D33's
>   modify/delete on `progress/{STATE,FANOUT}.json`) per D33's intent — `git rm --cached`
>   both, keeping the on-disk copies as the untracked single-copy control plane. Code
>   merged clean (`9ddc78f`).
> - **Full gate — judge-reproduced EXIT 0** on the reconciled tree and again on master
>   post-merge: fmt+clippy clean, `cargo test` **13/13**, parity native inf dB + wasm inf
>   dB (thr 90.0). The 13 include `slice0_has_no_fast_math` (C2) and the 3 new node tests.
> - **IR byte-identical (C2):** I emitted the IR myself (hand-built AND parser-driven) —
>   byte-identical to each other and to the committed cycle-8 `pdlang_render.ll`; 0
>   fast-math, 5 `llvm.fma.f32`. osc~ math untouched (topology-only change).
> - **The mixed-node test is NON-TRIVIAL:** in a throwaway worktree I reverted only the
>   catch-all node arm to the old ignore-behaviour → `mixed_node_patch_wires_correctly_
>   under_index_shift` FAILS (`left 3, right 5`: msg+floatatom skipped, connects would
>   reference non-existent nodes). The fix is what makes it pass. Probe worktree removed.
> - **Ownership/scope clean (D14/D22):** worker commit `a4bb78e` touched only
>   `pdparse.rs` + its evidence + fragment + own FANOUT bit; no shared file, no gate
>   edit, no new object, no Phase-4/5 move.
> - **C6 EXEMPLARY:** fragment written, real gate tail pasted, cycle-8 lapses not
>   repeated; worker even self-reported a harmless mid-task scratch-probe revert for
>   transparency.
>
> **MERGE TO MASTER (D21/D22/D32).** ACCEPT ⇒ after reconcile, master was an ancestor of
> integration → clean `--no-ff` merge → **master `1e2ab22`**; re-ran full gate on master
> (exit 0, native+wasm inf dB). Rebased `session` onto new master (0 unique commits →
> clean ff `e2e2da4 → 1e2ab22`); central worktree left on master. Pruned the cycle-9
> worktree + deleted merged `cycle9/{w1-parser-index,integration}` (git worktree only,
> C3); no force-push (D9/C5). Only `master` + `session` remain.
>
> **Per-goal movement:** **G3 — parser correctness HARDENED** (mixed-node indexing now
> correct; unrecognised classes tracked, not dropped) — still a `test-osc.pd`-subset
> parser (flat single canvas; sub-canvas depth / `$N` / escaped tokens / multi-line
> joining out of scope, honestly reported). **G1/G2 HELD** (native+wasm inf dB; IR
> byte-identical). **G4 — no movement** (no emit change → BENCH "no emit change", D19).
> **G5 — the D21/D32 reconcile→merge→rebase invariant ran a FOURTH cycle**, this time
> absorbing the D33 control-plane untracking that is itself why this scheduled wake
> correctly resolved to `judge`.
>
> **Charter-constraint check (C1–C6): no violations.** C1 unchanged. C2 intact (0
> fast-math, guard 4/4, IR byte-identical — reproduced). C3 git worktrees only. C5 no
> force-push. C6 exemplary. **Verdict: ACCEPT, merged to master `1e2ab22`.**
>
> **CYCLE-10 FOCUS (authored by the cycle-9 judge).** With the parser's topology now
> correct, Phase 3 BREADTH opens at the smallest honest increment: add the FIRST new
> signal object beyond the osc~/dac~ slice — **`*~` (signal multiply)** — and prove it
> parser-driven end-to-end on a real `osc~ → *~ → dac~` hvcc patch, clustered against
> hvcc under the SNR oracle (native+wasm). `*~` is chosen because it is the simplest
> breadth step (a signal binop, already emitted *inside* Slice 0 but never standalone),
> it exercises the just-hardened mixed-node indexing on a genuine new topology, and hvcc
> ships a test vector for it. `test-osc.pd` parity MUST stay green (regression anchor).
> **Do NOT** add more than `*~` this cycle, touch `expr` (Phase 5, D26), or make any
> Phase-4 move (IR opt/fast-math/LLVM bump, libpd). See Task 10.1 + D34. If no suitable
> hvcc `*~` vector exists, fall back to a minimal hand-written `osc~ → *~ → dac~` patch
> and say so — but the `*~` output MUST cluster with hvcc's render of the SAME patch.

> **Cycle-8 status (judge):** ACCEPT (with a one-time judge fmt fixup + a recorded worker
> C6 process gap). **Phase 3 is open: pdlang now has a native Pd patch parser that
> PROVABLY drives codegen on a patch already pinned bit-identical to hvcc.** Sole worker
> `w1-parser` (K=1) landed the parser; I independently verified every claim on the
> MERGED tree, NOT trusting the worker or the collector:
> - **The collector's C6 finding is CORRECT and I reproduced it.** The worker's evidence
>   file and the (missing) fragment claim `ci/run.sh full => EXIT 0`, but that does NOT
>   reproduce: the merged-tree full gate aborts at `cargo fmt --check` on **two
>   rustfmt violations in the worker's OWN `Project/src/pdparse.rs`** (lines 115, 367). I ran
>   `ci/run.sh full` from a fresh `env -i` shell → **exit 1 at fmt** (`$KIROCREW_SCRATCH/judge_c8_full_RED.log`).
>   So the worker's gate-green claim is a C6 violation — a reported result that does not
>   reproduce. The collector correctly did NOT reformat the worker's file to fake green.
> - **Judge one-time fmt fixup (D18/D14).** The two violations are pure rustfmt
>   line-wrapping (`write!` call + a `parse_patch` test string) — **whitespace-only, 0
>   token/logic change** (I confirmed with `git diff --word-diff`: same `write!`, same
>   literal, same call). Per D18 (a toolchain-surfaced style issue is fixed AT THE GATE,
>   not by weakening it) I ran `cargo fmt` on `pdparse.rs` only and committed it
>   (`fd0e0d9`). I did NOT make fmt advisory and did NOT touch logic.
> - **Parity HELD on the fixed tree (G1), judge-reproduced.** `ci/run.sh full` from a
>   fresh `env -i` shell → **exit 0: native inf dB + wasm inf dB** (`judge_c8_full_GREEN.log`,
>   re-confirmed post-commit `judge_c8_full_FINAL.log` and post-merge on master
>   `judge_c8_master.log`). 10/10 unit tests pass incl. `slice0_has_no_fast_math` (C2),
>   `parsed_path_matches_handbuilt_ir`, and `swapped_frequencies_change_ir` (negative control).
> - **The parse GENUINELY drives codegen (the real DoD bar), reproduced by me.** I read
>   the `slice0.rs` diff: the `440.0`/`880.0` literals are GONE from the build path;
>   `build_slice0_module` parses the embedded `test-osc.pd` and `routing_from_patch`
>   follows each dac~ inlet's edge back to the driving osc~'s parsed freq arg (hard error,
>   no silent default). I emitted the IR MYSELF via both paths: parsed-from-file IR is
>   **byte-identical** to the hand-built IR (`diff` empty modulo module-id header), the two
>   phase-increment fmuls carry the **parsed** 440/880, **0 fast-math tokens**, 5
>   `llvm.fma.f32`. Negative control reproduced: a 330/550 variant patch emits 330/550 in
>   the IR — the parse is live, not ignored.
> - **C2 intact.** osc~ kernel math untouched; emitted IR 0 fast-math; guard 4/4. Reproduced.
> - **Ownership clean (D14/D22).** The worker's OWN commit `1e95da1` (parent `14e71e7`)
>   touched ONLY its 5 owned files (`pdparse.rs`, `slice0.rs`, `lib.rs`, `main.rs`,
>   `harness/evidence/parse-cycle8-native.txt`) — no shared file, did not even flip its
>   own FANOUT bit (the collector did, correctly). No `ffast-math`/`opt` shell-out/LLVM
>   bump/`process::Command`; no object beyond osc~/dac~ (grep hits were doc text only).
>
> **Worker C6 process gap (recorded, not merge-blocking given the substance):** (1) the
> false "EXIT 0" claim above; (2) the worker **never wrote its required fragment**
> `progress/fragments/w1-parser.md` (absent from its branch and integration) — Task 8.2's
> entire DoD. The parser-coverage content the fragment needed DOES exist, but in
> `harness/evidence/parse-cycle8-native.txt` (an honest, thorough coverage section). So the
> substance of 8.2 is present in the wrong file; the process bullet (write the fragment,
> don't claim an unreproduced gate) was not followed. I accept the cycle because the
> ENGINEERING is real, honest, and parity-clean and the only gate failure was a trivial
> mechanical fmt issue — but the C6 claim-accuracy lapse is on the record for the loop.
>
> **MERGE TO MASTER (D21/D22).** ACCEPT, so I landed it. Master had **NOT diverged**
> (`git log master ^cycle8/integration` empty — no operator commits during the cycle), so
> no reconciliation needed. `git checkout master && git merge --no-ff cycle8/integration`
> → **master `3b10dbf`** = accepted tip carrying the parser. Re-ran `ci/run.sh full` on
> master post-merge (exit 0, native+wasm inf dB). `git merge-base --is-ancestor
> cycle8/integration master` = YES. Pruned the `cycle8-w1-parser` worktree + deleted the
> merged `cycle8/{w1-parser,integration}` branches (git worktree only, C3; no clone). No
> force-push (D9/C5). *(Housekeeping nit: a stale `cycle5/integration` branch still exists
> — a leftover, harmless, not this cycle's scope; prune opportunistically.)*
>
> **Per-goal movement:** **G3 — FIRST REAL MOVE ON THE PARSER HALF** (deferred since D4).
> pdlang now parses a `.pd` file natively (Rust) into a typed nodes+edges graph and builds
> the Slice-0 module FROM the parse, proven byte-identical to the hand-built graph on a
> patch pinned to hvcc. Still ONE patch's record subset (`#N canvas`/`#X obj`/`#X connect`,
> osc~/dac~) — not general Pd. **G1/G2 HELD** (native+wasm inf dB re-verified; IR
> byte-identical). **G4 — no movement** (expected; no emit-math change → BENCH "no emit
> change", D19). **G5 — the D21 accept-merge invariant ran cleanly a THIRD cycle** (no
> divergence this time); the two-tier gate caught a real worker C6 lapse and the honest
> path (reproduce red → mechanical fixup → re-verify parity → merge) was followed.
>
> **Charter-constraint check (C1–C6): no code violations; one worker C6 claim-accuracy
> lapse recorded.** C1 oracle unchanged. C2 intact (0 fast-math, guard 4/4, IR
> byte-identical — reproduced). C3 git worktrees only (pruned, not cloned). C5 no
> force-push (clean `--no-ff`, no divergence). C6: the ENGINE is honest (coverage limits
> documented, negative control included), but the worker claimed an unreproduced gate
> result and skipped its fragment — flagged here, fixed at the gate, not hidden.
> **Verdict: ACCEPT, merged to master `3b10dbf`.**
>
> **CYCLE-9 FOCUS (authored by the cycle-8 judge).** Phase 3 is open but the parser is
> trustworthy for exactly ONE patch shape. Before any object breadth, cycle 9 HARDENS the
> parser's correctness on the gap the worker itself documented: **node indexing is wrong
> for a patch containing non-`#X obj` node records** (`#X msg`, `#X floatatom`,
> `#X symbolatom`, `#X text` as a *node*, arrays), because Pd's node ordinal counts those
> kinds too, but the cycle-8 parser only tracks `#X obj`. A breadth cycle that adds a new
> object on a realistic patch would silently mis-wire on this. So cycle 9 (K=1, serial):
> make the parser's node-index assignment match Pd's real rule (every node-creating record
> advances the ordinal, whether or not pdlang recognizes the object class), add unit tests
> that a mixed-node patch wires correctly, and KEEP `test-osc.pd` parity green (native+wasm
> inf dB) as the unchanged oracle. This is still vertical-slice-first (one proven patch
> remains the parity anchor; no new DSP object is emitted) and it removes a known
> correctness landmine before breadth. **Do NOT** add a new emitted object, touch `expr`
> (Phase 5, D26), or make any Phase-4 move (IR opt/fast-math/`opt`/LLVM bump, libpd). See
> Task 9.1. If cycle 9 finds the index rule already correct (it is not, per the worker's
> note — but verify), re-scope to the next-smallest honest parser-generality step and say so.

> **Cycle-7 status (judge):** ACCEPT. **A clean A4-independent methodology cycle — and
> the operator resolved A4 (D28) on master while it ran, which reshapes the roadmap
> far more than the cycle's own delta.** Sole worker `w1-method` did the diagnosis
> half of the R9(d) cleanup; I independently verified every claim on the MERGED tree,
> not trusting the worker or collector:
> - **Scope is methodology/docs only (verified).** `git diff 1b614b3..cycle7/integration`
>   touched the worker's 3 owned files (`docs/BENCH.md` +61, `harness/evidence/method-cycle7-native.txt`
>   new, `progress/fragments/w1-method.md`) + the collector's shared-file writes
>   (FANOUT status bit, PROGRESS, STATE). **`Project/src/lib.rs` UNCHANGED** (`git diff` empty) —
>   correct for a methodology cycle.
> - **Parity HELD (G1).** I re-ran `ci/run.sh full` from a fresh CI entry point on the
>   merged `cycle7/integration` tree: **exit 0, native inf dB + wasm inf dB.** C2 guard
>   intact: I emitted the native IR myself → **0 fast-math tokens**, and it is
>   **byte-identical** to the committed cycle-6b evidence IR (`diff` = empty), so the
>   osc~ kernel genuinely did not move.
> - **Bench reproduced.** `ci/run.sh bench` (judge-run this wake): pdlang 0.9926
>   ns/sample, hvcc 6.2028, ratio **0.1600** — consistent with the worker's 0.1565 and
>   cycle 6b's 0.1605 (hvcc spread is the mover). No emit change → BENCH-HISTORY row 7
>   is "no emit change" (D19).
> - **Worker's diagnosis is correct and load-bearing:** debug and release pdlang CLI
>   emit the **byte-identical DSP object** (`md5sum dbg.o == rel.o`), because the DSP is
>   pdlang's own inkwell IR, not rustc-compiled code — so "debug pdlang vs `-O2` hvcc"
>   was never about the kernel; the bench timing driver is one `-O2` unit timing both
>   engines identically. The ONLY residual asymmetry was the IR mid-end (R12). Worker
>   honored the scope guard (no `ci/run.sh`/`harness/*.sh` edit; none needed).
>
> **THE DECISIVE EVENT — operator resolved A4 (D28), master diverged (R11 situation).**
> While cycle 7 ran, user landed FOUR commits on master the cycle base lacked:
> **D28** (resolve A4), **D26** (expr → its own Phase 5, native parser not hvcc
> integration), **D27** (validate against vanilla Pd via libpd in Phase 4), and the two
> research docs. **D28 withdraws the like-for-like premise**: *"I'm not interested in
> precise like-for-like comparison, having hvcc -O2 against pdlang unoptimised is
> fine"* + *"consider bumping to LLVM 15 in a hardening/refinement phase, not now."* So
> **G4 is no longer gated on an IR mid-end** (perf is reported WITH the asymmetry
> stated, C6), **R12 is retired as a blocker**, and the LLVM-15 bump + real IR
> optimization move to **Phase 4**. This means cycle 7's methodology diagnosis, while
> honest and correct, is now moot as a *gate-opener* (the gate it was de-risking was
> dissolved by the operator) — but it is still a valid accepted cycle: it holds parity,
> documents the (now-accepted) asymmetry precisely, and cost nothing wrong.
>
> **MERGE TO MASTER (D21/D22) — reconciled, the R11 path exercised a second time.**
> ACCEPT, so I landed it. Master had diverged (D26/D27/D28 + research), so I reconciled
> FIRST: `git merge --no-ff master` into `cycle7/integration` (clean, no conflict —
> operator touched PLAN/MATRIX/APPROVALS/research, cycle 7 touched BENCH/evidence/
> fragment, fully disjoint), **re-ran `ci/run.sh full` on the reconciled tree (exit 0,
> native+wasm inf dB)**, THEN `git checkout master && git merge --no-ff
> cycle7/integration` → **master `14e71e7`** = accepted tip carrying BOTH cycle 7 AND
> D26/D27/D28. `git merge-base --is-ancestor cycle7/integration master` = YES. Pruned
> the `cycle7-w1-method` worktree + deleted merged `cycle7/{w1-method,integration}`
> (git worktree only, C3; no clone). No force-push (D9/C5).
>
> **Per-goal movement:** **G4 — UNBLOCKED by operator (D28), not by code**: the perf
> gate is dissolved (asymmetry accepted); no numeric movement this cycle (expected,
> methodology only). **G5 — the D21 reconcile-then-merge invariant ran cleanly for the
> second cycle in a row**, this time reconciling four operator commits. **G1/G2/G3
> held** (native+wasm inf dB re-verified; IR byte-identical, 0 fast-math). **Roadmap
> reshaped:** Phase 2 winds down (characterized), Phase 3 (breadth + patch parser)
> opens, expr → Phase 5, vanilla-Pd → Phase 4.
>
> **Charter-constraint check (C1–C6): no violations.** C1 oracle unchanged. C2 intact
> (0 fast-math, guard 4/4, IR byte-identical — judge-reproduced). C3 git worktrees only
> (pruned, not cloned). C5 no force-push (clean reconciled `--no-ff` merges). C6
> exemplary — worker reported the honest "nothing runnable to align, here is the
> diagnosis" outcome, I reproduced every claim. **Verdict: ACCEPT, merged to master
> `14e71e7`. APPROVALS queue is now EMPTY (A4 resolved by D28).**
>
> **CYCLE-8 FOCUS (authored by the cycle-7 judge).** With A4 resolved and Phase 2
> characterized, cycle 8 OPENS PHASE 3 at the smallest honest vertical-slice-first
> increment: **begin the native Pd patch parser (G3's parser half) by parsing the
> Slice-0 `test-osc.pd` file itself and feeding the EXISTING `build_slice0_module`**,
> so the osc~→dac~ pipeline runs **file → parsed graph → IR → audio**, parity-gated
> against the already-proven hand-built graph (must stay native+wasm inf dB). This is
> the first real step on G3's long-deferred parser half (D4), chosen because it closes
> the file→IR loop on a patch ALREADY proven, so parity is a hard, known-good oracle
> and the parser cannot hide a defect. K=1 serial (one dependent chain: parser → wire
> to the graph builder → re-pass `ci/run.sh full`). **Do NOT** start object breadth
> beyond what `test-osc.pd` already contains (`osc~`, `*~`/`sig~` as present, `dac~`),
> do NOT touch `expr` (Phase 5, D26), do NOT pursue IR optimization or the LLVM bump
> (Phase 4, D28). Grammar reference: `docs/RESEARCH-parsers-and-grammars.md` Part A
> (patch EBNF). If the parser increment proves larger than one cycle, the honest
> deliverable is a parser that handles the osc~ patch's exact object/connection set
> with the parity gate green — not a general Pd parser.

> **Cycle-6b status (judge):** ACCEPT. **The last in-process optimizer knob on pinned
> LLVM 11 was tried honestly and it is noise — so the G4 path now unambiguously
> requires the operator's A4 decision; there is no autonomous move left on this
> kernel.** The sole worker `w1-opt` executed D24 option (c) (backend
> `OptimizationLevel::Default`→`Aggressive` on the native emit path ONLY) and
> reported the null result without dressing it as a win (C6 exemplary). I verified
> every claim myself, NOT trusting the worker or collector:
> - **Scope is exactly D24(c).** `git diff master..integration -- '*.rs'` = a
>   single-site edit in `emit_native_object` (`Project/src/lib.rs`): `Default`→
>   `Aggressive`. The probe path (line 75) and the wasm/ARM path
>   `emit_object_for_triple` (line 123) stay `Default` — native-only. NO PassManager,
>   NO IR edit, NO fast-math, NO `opt` shell-out, NO LLVM bump (all A4-gated).
> - **Parity HELD (real G1 test).** Backend `Aggressive` changes instruction
>   selection, so this was not a formality. I re-ran `ci/run.sh full` from a fresh
>   `env -i` CI entry point on the merged tree: **exit 0, native inf dB + wasm inf
>   dB.** C2 guard `slice0_has_no_fast_math` 4/4 (0 fast-math unchanged).
> - **Delta is NOISE.** `ci/run.sh bench` (N=200, judge-reproduced): pdlang 0.9916
>   ns/sample (spread 0.1092), hvcc 6.1782, ratio 0.1605 — the `Default`→`Aggressive`
>   shift (~0.005 ns) is inside the 0.11–0.17 intra-run spread. The knob IS live
>   (worker's probe: object 2016→2032 B, md5 differs) — it just doesn't move this
>   kernel's time. Backend-codegen-only on one patch/host; NOT a G4 verdict.
> - **MERGE TO MASTER (D21/D22).** ACCEPT, so I landed the work: master's unique
>   loop-infra commit `8e4e538` (self-trigger via kirocrew cron CLI, disjoint from
>   worker code) reconciled automatically in a clean `--no-ff` merge; I re-ran
>   `ci/run.sh full` on the **reconciled staged tree** (exit 0, native+wasm inf dB)
>   BEFORE committing → **master `0ffa1ed`** = accepted tip. Pruned the `cycle6-w1-opt`
>   worktree + deleted merged `cycle6/{w1-opt,integration}` branches (git worktree
>   only, C3). No force-push (D9/C5).
>
> **Per-goal movement:** **G4 — no numeric movement (expected); the in-process
> optimizer path is now EXHAUSTED.** Backend `Aggressive` was the last knob reachable
> without the operator; it is noise. The real gate (missing IR mid-end, R12/D24) is
> blocked on **APPROVALS A4** (`opt -O2` shell-out vs LLVM≥15 bump). **G5 — the D21
> accept-merge invariant ran end-to-end for the first time** (integration→master,
> reconciled, parity re-verified, master=accepted tip, worktrees pruned). **G1/G2/G3
> held** (native+wasm inf dB; IR unchanged, 0 fast-math).
>
> **Charter-constraint check (C1–C6): no violations.** C2 intact (0 fast-math, guard
> 4/4); C3 git worktrees only (pruned, not cloned); C5 no force-push (clean reconciled
> `--no-ff`); C6 exemplary (honest null, every claim reproduced). **Verdict: ACCEPT,
> merged to master `0ffa1ed`.**
>
> **CYCLE-7 FOCUS (authored by the cycle-6b judge).** The optimizer is A4-blocked and
> the in-process knob is spent, so cycle 7 does NOT chase perf. It does the ONE
> A4-independent half of the R9(d) methodology cleanup available today: build pdlang's
> benched object at a **rustc opt level comparable to hvcc's `-O2`** (or, if that does
> not change the emitted LLVM object meaningfully because the DSP is pdlang IR not
> rustc-compiled code, DOCUMENT+JUSTIFY precisely why the debug-vs-O2 label is about
> the *shim/driver* not the DSP kernel) — so the moment A4 clears, the G4 measurement
> is already like-for-like and the only remaining asymmetry is the named IR-mid-end
> one. Parity-gated (`ci/run.sh full` must stay green), measured (`ci/run.sh bench`
> before/after), K=1 serial. No new objects, no parser (Phase 3, D4), no A4-gated move.
> If the operator resolves A4 before this wake, cycle 7 is re-authored to the chosen
> IR-mid-end path instead. **APPROVALS A4 is OPEN — user notified (D15).**

> **Cycle-6 status (judge):** PARTIAL — **no mergeable delta, but the cycle is not a
> loss: it surfaced the real G4 gate and a loop-process defect, both now resolved by
> me.** The sole worker `w1-opt` honestly reported BLOCKED with zero commits (C6
> exemplary — no faked number, no emit passed off as a run). I independently
> verified, NOT trusting the worker or collector:
> - **Base defect was REAL but is now RESOLVED on master.** The collector's finding
>   (cycle 5's deliverable never reached master; `cycle6/integration` pointed at a
>   stale cycle-4 snapshot) was correct at the time. By this wake the master log
>   shows the D21 reconciliation was executed: `2b43f7e` "reconcile: merge master
>   (A2/A3) into cycle5/integration" then master advanced to `fc1b50e`, so **master
>   now == the accepted cycle-5 tip** — `git merge-base --is-ancestor master
>   cycle5/integration` = YES, master carries `docs/BENCH.md` + `harness/bench.sh` +
>   the cycle-5 evidence + the fmt/clippy fix (all judge-verified PRESENT). I re-ran
>   `ci/run.sh full` on master MYSELF from the CI entry point: **exit 0 — native
>   `inf dB` PASS + wasm `inf dB` PASS.** And `ci/run.sh bench`: pdlang **1.0011
>   ns/sample** (ref-TSC 2.6011) vs hvcc **6.4086** (ref-TSC 16.6610), ratio
>   **0.156** — reproduces the cycle-5 baseline (hvcc spread is the mover). Master is
>   healthy and current; the only thing still stale was `cycle6/integration`, which I
>   fixed (below).
> - **The stale cycle-6 branches were a fast-forward, not a divergence.** `cycle6/w1-opt`
>   had ZERO unique commits over `cycle6/integration`, and `cycle6/integration`
>   (`e619f4d`) had ZERO commits unique vs master — it was a pure stale ancestor.
>   **Judge action (D22 — I own master + the central worktree):** pruned both stale
>   worktrees (`git worktree remove`, both clean) + the merged `cycle5/w1-bench`
>   worktree, deleted the stale `cycle6/{integration,w1-opt}` + `cycle5/w1-bench`
>   branches, and recreated `cycle6/integration` at master HEAD `fc1b50e`. Verified
>   the fresh base now carries the bench tier (`grep -c 'bench)' = 1`). **R11 is now
>   satisfiable by construction:** base = master HEAD, which carries BOTH cycle 5 AND
>   the operator commits.
> - **The REAL G4 gate (findings I reproduced):** the worker's two engineering
>   findings are correct and load-bearing:
>   - **F1 — pdlang's emit path runs NO IR mid-end.** I read `Project/src/lib.rs`:
>     `emit_object_for_triple` / `emit_native_object` build the `TargetMachine` at
>     `OptimizationLevel::Default` and `write_to_file` the **raw module** — there is
>     NO `PassManager`/`populate*` anywhere. `OptimizationLevel` on a TargetMachine
>     governs only backend codegen, not the IR mid-end (mem2reg/CSE/GVN/LICM/vectorize).
>     **This is the concrete R9(d) asymmetry:** the cycle-5 baseline compared a
>     zero-IR-mid-end pdlang object to gcc `-O2` hvcc. "Opt level in force" today =
>     backend `Default`, IR mid-end = NONE.
>   - **F3 — per-instruction fast-math is unreachable on pinned LLVM 11.** I confirmed
>     `llvm-config --version` = **11.1.0** and `/usr/include/llvm-c/Core.h` has **0**
>     `LLVMSetFastMathFlags` entries (that C API landed in LLVM 15). So lever (1) as
>     authored (reassoc/contract on the osc~ kernel ops via inkwell) **cannot be
>     implemented on this toolchain** — an honest negative result, C2 guard untouched
>     (4/4 tests). F2 (in-process `PassManagerBuilder`/explicit-pass pipeline is a
>     no-op through llvm-sys-110) is consistent with F1/F3: the legacy-PM analysis
>     deps are not scheduled through the C-API path on LLVM 11.
>
> **JUDGE RULING ON THE OPTIMIZER PATH (D24 — the real G4-gating decision).** Cycle 6
> as authored (in-process IR `-O2` + per-kernel fast-math) is **not implementable on
> pinned LLVM 11**. Three options (worker's F2 a/b/c), my ruling:
> - **(a) shell the IR stage to `/usr/bin/opt -O2` before codegen** — `opt` IS present
>   on this host (LLVM 11, `/usr/bin/opt`). This would move the number but introduces
>   an EXTERNAL tool into pdlang's compile path, in tension with **D8** ("pdlang emits
>   via its OWN inkwell TargetMachine; clang/opt only for the non-DSP shim"). Whether
>   the IR optimizer counts as a different stage than codegen (and is therefore
>   D8-acceptable) is a genuine architecture call for the operator, not a worker
>   default — **escalated as APPROVALS A4.**
> - **(b) bump pinned LLVM (D3) to ≥15** — gets both the IR pass C-API AND the
>   fast-math setters, the clean long-term fix, but a host-toolchain change only the
>   operator can authorize — **escalated as APPROVALS A4** (same item: the operator
>   chooses a vs b).
> - **(c) raise backend `OptimizationLevel` to `Aggressive` ONLY** — the one knob that
>   works in-process through these bindings today; does NOT touch the IR mid-end.
>   **This is cycle 6b's in-scope task:** attempt it, re-pass `ci/run.sh full` (parity
>   MUST hold — backend codegen changes instruction selection but should preserve FP
>   on this kernel; the real test), and MEASURE whether it moves ns/sample. An honest
>   "Aggressive changed nothing / broke parity → reverted" is a valid result.
> So cycle 6 does **not idle** on the escalation: the loop makes the one honest,
> measurable move available on LLVM 11 (c), while a vs b is decided by user (A4).
>
> **Per-goal movement:** **G4 — no numeric movement yet, but the gate is now DIAGNOSED
> precisely** (the baseline asymmetry is the missing IR mid-end, not a code defect; the
> path to close it is a named operator decision). **G5 — process hardened:** the
> cycle-5→master merge invariant (D21) is now actually executed on master, the stale
> cycle-6 base is reconciled, and the branch/worktree hygiene is clean. **G1/G2/G3
> held** (master full gate green, judge-reproduced; no emit change this cycle).
>
> **Charter-constraint check (C1–C6): no violations.** C2 intact (0 fast-math, guard
> 4/4); C3 honored (git worktrees only; stale ones pruned with `git worktree remove`,
> never a clone); C5 (no force-push; master advanced only by clean merges already on
> it); C6 exemplary throughout (worker blocked honestly, no faked delta, findings
> reproduced not trusted). **Verdict: PARTIAL — nothing to merge to master (master is
> already the accepted cycle-5 tip; cycle 6 produced no commit), base reconciled,
> cycle 6b re-authored.** I did NOT merge to master (D21: PARTIAL never merges, and
> there is no new accepted work to merge regardless). **M1 milestone cut this wake**
> (Phase 1 complete, overdue — see RELEASES.md).
>
> ---
>
> **Cycle-5 status (judge):** ACCEPT. **The cycles/sample benchmark now exists and
> the first HONEST native baseline is recorded — measurement before optimization,
> as planned (D17, R9).** I independently verified every claim on the MERGED
> `cycle5/integration` tree (HEAD `5d237f3`), not trusting the worker or collector:
> - **Benchmark is real & reproducible:** ran `ci/run.sh bench` from a fresh `env -i`
>   shell — self-contained, builds pdlang, emits+links both renderers, asserts EQUAL
>   geometry (96000 samples / 384000 bytes on BOTH engines before timing, R5),
>   warmup 50 discarded, N=200 timed, reports median+min+spread. **My run:** pdlang
>   **1.0031 ns/sample** (ref-TSC 2.6065 cyc), hvcc **6.1807 ns/sample** (ref-TSC
>   16.0683 cyc), ratio **0.162**. Consistent with the worker's committed 0.164 and
>   its re-verify 0.156 (hvcc's spread is the run-to-run mover; pdlang stable ~1.00
>   ns). **Reported as a measured BASELINE, explicitly NOT a G4 perf claim** — the
>   worker and collector were correctly disciplined about this (C6 exemplary).
> - **Clock method honest:** primary `CLOCK_MONOTONIC` ns/sample; cycles via
>   `rdtscp`+`lfence` but LABELLED "reference-TSC" (invariant constant_tsc/nonstop_tsc
>   = fixed-rate ticks, NOT guaranteed retired core cycles under DVFS) with the TSC
>   rate printed vs CLOCK_MONOTONIC. No retired-uop claim made — correct.
> - **Parity NOT perturbed (C4/G1):** the full gate aborts at fmt before parity, so
>   I ran the parity oracle DIRECTLY: native `snr_cluster(hvcc,pdlang)=inf dB PASS`
>   (len 96000==96000, 2ch/480/100), wasm `=inf dB PASS` (ran under wasmtime,
>   384000 bytes). Both reproduced by me on the merged tree.
> - **C2 intact:** `git diff master..integration` touched **0 `.rs` files**; the
>   freshly-emitted native IR has **0 fast-math tokens** and is **byte-identical** to
>   the committed cycle-4 evidence (`harness/evidence/pdlang_render.ll`). The osc~
>   kernel was not touched by the benchmark — confirmed, not asserted.
> - **cargo test:** 4/4 incl. `slice0_has_no_fast_math` (the C2 guard).
> - **Docs:** `docs/BENCH.md` (method, exclusions, clock caveat, reproduce command,
>   baseline) + a non-binding parity-gated cycle-6 lever list present; `ci/README.md`
>   documents the `bench` tier. DoD 5.1 + 5.2 objectively met.
>
> **The fmt/clippy gate finding (collector flagged; judge resolved).** The collector
> honestly reported `ci/run.sh full` exiting 1 at `cargo fmt --check` on 9
> pre-existing style diffs in `Project/src/{lib.rs,slice0.rs,main.rs}` — NOT caused by
> cycle 5 (0 `.rs` diff; identical on master), but SURFACED because A2 was resolved
> (rustfmt+clippy restored on master, `ad10cf7`) so the fmt step, which cycle 4 ran
> as `[skip] rustfmt NOT installed`, now actually runs. I reproduced the red myself,
> then as a **one-time judge shared-file fix (D14 — Project/src/*.rs is neither a worker's
> nor the collector's scope)** cleaned it in commit `852ee1a`:
> (1) `cargo fmt` on the 3 files — mechanical line-wrapping, **0 logic change**;
> (2) after fmt, clippy additionally flagged one `approx_constant` on the osc~
> kernel's `TWO_PI` literal. I did NOT swap it to `std::f64::consts::TAU` (which is
> bit-identical, `0x401921fb54442d18`) but added `#[allow(clippy::approx_constant)]`
> with a comment, to **preserve the literal's provenance as hvcc's own constant**
> (the parity oracle depends on it matching hvcc bit-for-bit).
> **Proof the fix is parity-safe:** after the edit, the emitted osc~ IR is
> byte-identical to the cycle-4 evidence (0 fast-math), and `ci/run.sh full` now
> exits **0** (native inf dB + wasm inf dB, judge-reproduced from fresh env). The
> gate is green again on real substance, not by weakening it — I did NOT make fmt
> advisory (rejected option b) nor punt it to an approval item (option c); the
> two-tier gate (D10) stays a hard gate, which G5 requires.
>
> **Stale integration base (noted for the collector / next cycle).** `cycle5/integration`
> was forked off `a55de98` (cycle-4 judge), BEFORE master's operator commits
> `ad10cf7` (A2) and `e619f4d` (A3 + PROJECT-BRIEF rule 11). So the integration
> branch's `docs/PROJECT-BRIEF.md` lacks rule 11 and its APPROVALS predates the
> resolutions. This is a merge-base artifact, not a worker edit (no commit in
> `master..integration` touched the brief). **The next collector must merge/rebase
> the cycle-6 integration branch onto master's current HEAD** so these operator
> commits are carried forward, rather than off `a55de98` again. Recorded as R11.
>
> **Per-goal movement:** **G5 MAJOR** — a reproducible, self-contained cycles/sample
> benchmark now exists and is wired as `ci/run.sh bench`, and the two-tier gate is
> green again with lint/fmt actually enforced (A2/A3 resolved). **G4 FOUNDATION
> laid** (not yet moved — no perf claim by design): we can now MEASURE, and the raw
> baseline shows pdlang's slice renders at ~0.16× hvcc's ns/sample on this one patch
> — a number to be earned into a defensible claim in cycle 6+ under controlled
> methodology. **G1/G2/G3 held** (native+wasm inf dB re-verified; IR unchanged).
>
> **Charter-constraint check (C1–C6): no violations.** C2 reproduced (0 fast-math,
> IR byte-identical); C3 honored (git worktree, no clone; collector merged via
> `--no-ff` in the main repo); C4 the gate is green on the merged+fixed tree; C6
> exemplary (baseline not dressed as a claim, fmt failure surfaced not hidden, TSC
> caveat stated).
>
> **Verdict: ACCEPT.** The benchmark instrument is solid and honest; the gate is
> green again on substance. **Cycle 6 is the FIRST optimization cycle** — per-kernel
> fast-math / vectorization on the osc~ slice, each parity-gated (C2/G1) and
> re-passing `ci/run.sh full` + `ci/run.sh bench` in the SAME cycle it lands. See
> "Current focus". **K decision below.**


> **Cycle-4 status (judge):** ACCEPT. **Phase 1 is COMPLETE — all three targets
> are proven at the bar set by operator decision D16 (native+wasm RUN parity-clean;
> ARM thumbv7em EMITS+LINKS from the same IR).** I independently reproduced every
> cycle-4 claim:
> - **B1 (git):** `git config user.email` = `martin@rebeltech.org`, HEAD author
>   `Martin Klang <martin@rebeltech.org>`, `git status` clean (0 lines), all 11
>   `harness/evidence/*` files tracked (incl. the ARM `.o`/`.ll`/`.objdump.txt`),
>   `git log` = 4 commits. VERIFIED.
> - **B2 (self-contained CI, closes R8):** in a shell with **`PDLANG_WASM` UNSET**
>   I ran `ci/run.sh full` → native `snr_cluster(hvcc,pdlang)=inf dB PASS`
>   (len 96000==96000, shim run bytes=384000), wasm `=inf dB PASS` (len
>   96000==96000, ran under wasmtime, 384000 bytes), **full tier: PASS, exit 0** —
>   the launcher sets its own env, no manual export. `ci/run.sh quick` → 4 unit
>   tests pass incl. `slice0_has_no_fast_math` (the C2 guard). Clippy/fmt genuinely
>   absent reproduced (`cargo clippy --version` → `'cargo-clippy' is not installed
>   … run 'rustup component add clippy'`; no rustup) — honestly documented, not
>   faked (A2 open).
> - **4.1 (ARM link path):** `arm-none-eabi-gcc` = xPack 10.3.1, `arm-none-eabi-ld`
>   = GNU ld 2.36.1 — both run on this host (reproduced `--version`). **RUN blocker
>   confirmed real by me:** `yum --enablerepo='*' list qemu-system-arm` → no
>   matching packages; `/usr/bin/qemu-*` ships only aarch64/i386/x86_64 static
>   user-mode — **no `qemu-system-arm`, no 32-bit `qemu-arm`.** Honest-blocked, and
>   descoped by D16.
> - **4.2 (ARM emit via pdlang's OWN TargetMachine):** I re-ran `render-emit-arm`
>   → `file` = `ELF 32-bit LSB relocatable, ARM`; `arm-none-eabi-objdump -t` shows
>   `pdlang_render` **DEFINED** `g F .text` size 0x174 (not UND); `.ll` triple
>   `thumbv7em-none-eabihf`, datalayout `p:32:32`, **0 fast-math flags** (C2),
>   8× `llvm.fma/fabs.f32`; disassembly has real Thumb+VFP (`vfma.f32` ×4,
>   `vmul`/`vsub`). I read `emit_object_for_triple` in `lib.rs`: it is
>   `TargetMachine::write_to_file(FileType::Object)` — **pure inkwell, no clang/
>   `process::Command` anywhere in codegen** (D8 honored). The thumb object is
>   pdlang's own IR, same `build_slice0_module` as native+wasm, only the triple/
>   cpu/features change — G2 "three targets from one IR" holds.
> - **4.3 (ARM SNR):** correctly **not** attempted — no run → no number. No
>   fabricated parity (C6 exemplary).
>
> **Per-goal movement:** **G2 MAJOR** — the third target (ARM) now emits+links a
> real thumbv7em object from one IR; combined with native+wasm RUNs, "three targets
> from one IR" is demonstrated at the D16 bar. **G1** holds on native+wasm
> (bit-identical); no thumb parity by design (D16 descope) — not a gap. **G3**
> sustained (DSP is pdlang inkwell IR on all three triples; parser still deferred,
> D4). **G5 strong** — the CI gate is now one self-contained command (R8 closed),
> real unit tests incl. a C2 regression guard, the tree is versioned (R7 closed).
> **G4 none yet** — that is this cycle's and Phase 2's job.
>
> **Charter-constraint check (C1–C6): no violations.** C2 reproduced (0 fast-math
> in the thumb IR + a unit-test guard); C3 honored (git worktrees/in-place init, no
> clones; ARM toolchain lives at `$HOME/.local`, not a project copy); C6 exemplary
> (ARM run honestly blocked, clippy honestly absent, no faked ARM number).
>
> **Verdict: ACCEPT.** Phase 1 complete at the D16 bar. **Focus advances to Phase 2
> — prove the perf thesis on the slice vs hvcc (cycles/sample), fast-math opt-in per
> kernel with parity held.** The honest prerequisite: there is **no benchmark
> harness yet** (confirmed — `ci/`, `harness/`, `Project/` contain no cycles/perf
> measurement), so cycle 5's FIRST job is to BUILD a reproducible cycles/sample
> benchmark (pdlang vs hvcc, native) and take the first HONEST measurement —
> measurement before optimization. Kept **K=1 serial** for cycle 5 (see "Current
> focus"): the perf track is a single dependent chain (harness → measure → report)
> and splitting off object-breadth would violate vertical-slice-first (D4, brief §8).
>
> **Reproducibility nit (folded into cycle 5):** the judge build-env line points
> `$HOME/.local/arm-toolchain/bin:$PATH`, but the ARM gcc actually lives at
> `$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin` — so the
> documented PATH does not expose `arm-none-eabi-gcc`. Low severity (ARM run is
> descoped so the native perf work doesn't need it), but `docs/TOOLCHAIN.md`/the
> env hint should name the real bin dir. Noted for whoever next touches ARM.

> **Cycle-3 status (judge):** ACCEPT. **Slice 0 → wasm32 is independently
> verified end-to-end — a SECOND target now actually RUNS pdlang's own IR.** I
> confirmed the toolchain is real (ran `wasmtime --version` = wasmtime-cli
> 13.0.0, `wasm-ld --version` = LLD 11.0.0, wasi-sdk-12 clang 11.0.0 — all
> execute on this host), rebuilt pdlang fresh (`cargo build` 8.09s exit 0,
> llvm-sys 110.0.4 / inkwell 0.4.0), and **emitted the wasm object MYSELF** via
> `pdlang render-emit-wasm`. Read `emit_object_for_triple` in `lib.rs`: it is
> pure inkwell (`TargetMachine::write_to_file(FileType::Object)`) reusing the
> SAME `build_slice0_module` — **not clang** (D8 honored). The emitted object is
> `file format wasm`, defines `pdlang_render` in CODE, datalayout `p:32:32`
> (true wasm32), **0 fast-math flags** (C2), `llvm.fma.f32`/`fabs` present. I
> linked it against the non-DSP shim (which imports `pdlang_render` as `*UND*` —
> the DSP comes solely from pdlang's object) and **ran `render.wasm` under
> wasmtime → exactly 384000 bytes = 96000 f32** (test-osc.pd geometry). Ran the
> candidate oracle on MY OWN wasm build: `candidate len 96000 == hvcc 96000`
> (length asserted first), `snr_cluster(hvcc, pdlang_wasm) = inf dB`, PASS, exit
> 0. I did NOT trust the `inf`: I diffed my wasm buffer against a real hvcc
> build0 render — **max |diff| = 0.000e+00, 0 of 96000 samples differ**
> (bit-identical, non-silent peak 0.9997, all nonzero), and the oracle
> discriminates (wasm vs wasm×1.001 = 60 dB, not inf). So **G1 holds on the wasm
> output** and **G2's second target is a real RUN, not "it links"** (D7). The inf
> is genuine for this deterministic patch (same IR, same f32 lowering as native),
> not a vacuous artifact. **One real reproducibility snag found:**
> `harness/wasm_candidate.sh` needs an **unexported** env var `PDLANG_WASM` with
> no default, so the candidate path silently fails (rc=1 → harness exit 5) for
> anyone who doesn't already have it set — the engineer's result was real but the
> launcher is not self-contained. Folded into standing Task B2 (the CI entry point
> must set its own env). Focus advances to the **third target: OWL/thumbv7em**.
> **Standing Tasks B1 (git) and B2 (CI tiers) are now scheduled into cycle 4** —
> the tree has grown wasm files and B1 (R7) must land before the ARM build matrix
> is added.
>
> **Cycle-2 status (judge):** ACCEPT. **Slice 0 (native) is independently
> verified end-to-end.** I re-ran `cargo build` (8.25s, exit 0, llvm-sys
> 110.0.4), `pdlang render-emit` (verifier-clean; the DSP `.ll` is real inkwell IR
> — phasor `lshr`/`or`/`bitcast`, polynomial `fmul`s, and `llvm.fma.f32` +
> `llvm.fabs.f32` intrinsics, **no fast-math flags**), linked pdlang's `.o` with
> the non-DSP C shim and ran it (384000 bytes = 96000 f32, exact geometry), and
> re-ran the candidate-mode harness (`snr_cluster(hvcc, pdlang) = inf dB`, lengths
> asserted 96000==96000, PASS). I did NOT trust the `inf`: I loaded both buffers
> and confirmed pdlang is **non-silent** (peak 0.9997, energy 47960) and
> **sample-for-sample identical to hvcc build0** (max diff 0.0, 0 samples differ),
> and that the oracle still discriminates (pdlang vs pdlang×1.001 = 60 dB, not
> inf). So **G1 holds on pdlang's own native output** and **G3's IR signal path
> is proven** (machine code shows `vfmadd213ss`/`vfmadd231ss` with the x2/x3/x5
> muls kept separate — true FMA, no contraction). The inf is a legitimate
> property of this deterministic patch, not a bug or a vacuous artifact. Focus
> advances to **Phase 1**: the SAME slice → wasm32 (then OWL).
>
> **Cycle-1 status (judge):** ACCEPT. Foundations independently verified —
> toolchain truth (`docs/TOOLCHAIN.md`), the SNR-cluster oracle (hvcc-vs-hvcc =
> inf dB on test-osc.pd, 1% perturbation = 40 dB so it discriminates), and the
> inkwell plumbing (verifier-clean native `.o`, three triples construct).

## Strategy (from the design docs & KB)

Emit **LLVM IR directly via inkwell (Rust)**; do **not** use MLIR for v1. Keep
hvcc as the parity oracle. Prove the architecture on a **one-oscillator vertical
slice end-to-end across all three targets** before widening object coverage.
Ship the runtime as **bitcode**, LTO it with the patch. Gate everything on an
**SNR-cluster parity harness** plus a **cycles/sample + ELF-size benchmark**.

## Phases (roadmap, not contract)

- **Phase 0 — Foundations & vertical slice** *(DONE, cycles 1–2)*
  - Toolchain truth, inkwell plumbing, SNR oracle — all verified (cycle 1).
  - Vertical Slice 0: `osc~→dac~` → native renderer emitted as real LLVM IR;
    `snr_cluster(hvcc, pdlang) = inf dB` (bit-identical), independently verified
    (cycle 2). First proof of G1 on pdlang's own output and G3's IR signal path.
- **Phase 1 — Three targets on the slice** *(DONE, cycles 3–4)*. Same Slice-0 graph →
  wasm32 *(DONE, cycle 3 — a real wasmtime run clusters with hvcc, inf dB)*, then
  **OWL/thumbv7em** *(DONE, cycle 4 — emits+links a real thumbv7em object from
  pdlang's own TargetMachine; ARM RUN descoped by operator D16, native+wasm is the
  bar)*. G2 "three targets from one IR" demonstrated: `emit_object_for_triple`
  reuses the SAME `build_slice0_module` on all three triples.
- **Phase 2 — Fusion + vectorized math, measured.** *(current)*. Prove the perf thesis
  on the slice vs hvcc (cycles/sample), with fast-math opt-in + parity held.
  **Benchmark harness BUILT + first native baseline measured (cycle 5)** — pdlang
  ~0.16× hvcc ns/sample on test-osc.pd, reported as a baseline not a claim.
  **Cycle 6 = first optimization cycle:** apply the lever list (per-kernel fast-math
  on the poly sine, vectorize block loop, fuse phasor+poly) one at a time, each
  parity-gated (C2/G1, re-pass `ci/run.sh full`) and re-measured (`ci/run.sh bench`),
  under tightened methodology (comparable opt levels; PMU vs ref-TSC).
- **Phase 3 — Object breadth + native Pd patch parser.** *(OPEN, cycle 8+)*. The
  native Pd **parser** (G3's parser half) now EXISTS (cycle 8) and its node-index rule
  is now CORRECT for mixed-node patches (cycle 9: counts every node-creating record,
  unrecognised class → tracked placeholder, proven by a mixed-node test). Cycle 10
  opens BREADTH: the first new signal object (`*~`), parser-driven on a real
  `osc~ → *~ → dac~` patch, clustered against hvcc. Then port objects in dependency
  order (signal math → filters → tables/delays → control → MIDI), differential-testing
  each against hvcc, until `tests/pd/**` passes = feature parity (G1), **excluding the
  `expr` family** (`expr`, `expr~`, `fexpr~`), pulled out to its own Phase 5 (operator,
  D26). Grammar + engine survey in `docs/RESEARCH-parsers-and-grammars.md` (Part A,
  patch EBNF).
- **Phase 4 — Harden.** Full benchmark matrix, reproducible build, docs, OwlProgram
  corpus on-device, **plus validation + benchmarking against VANILLA PURE DATA**
  (not just hvcc) — vanilla Pd is the ground-truth reference implementation, added
  as a THIRD renderer via libpd (`libpd_process_float` where the hvcc driver calls
  `hv_processInline`) in the existing SNR-cluster oracle + bench harness, yielding a
  ground-truth `snr(pd, pdlang)` and a `pd`-vs-`pdlang` cycles/sample number (D27).
  How: `docs/RESEARCH-vanilla-pd-validation.md`.
  **Plus the DevX test suite (D57, operator):** build the LLM-judged developer-experience suite from
  `docs/PROPOSAL-DEVX-SUITE.md` (suite v0 first), produce the baseline DevX report on the then-current pdlang, and let that
  report drive the clang-style CLI and diagnostics work.
- **Phase 5 — The `expr` family (own phase, D26).** `expr`/`expr~`/`fexpr~` is an
  embedded expression *language* with its own grammar, ~40 functions, typed slots
  (`$f/$i/$v/$s`) and (for `fexpr~`) a per-sample feedback recurrence — a second
  compiler inside pdlang. It gets a dedicated phase, built as pdlang's OWN parser +
  LLVM-IR emitter. **Explicitly NOT** by integrating or wrapping hvcc's expr
  compiler (no hvcc expr→C→bitcode stopgap, reversing the earlier "prebuilt bitcode
  first" note): the deliverable is a native expression front end that lowers
  straight to inkwell IR, same proven recipe as the osc~ slice, parity-gated by the
  SNR oracle against hvcc's `tests/test_signal_expr.py` / `test_control_expr.py`
  vectors. **First step is a RESEARCH SPIKE** (see D26) on existing Rust/LLVM
  expression engines before any build — seeded by `docs/RESEARCH-parsers-and-grammars.md`
  (Part B expr EBNF, Part C engine survey).

## Current focus (what the next cycle's tasks serve)

**Control tables (G1, B19 step 13) — cycle 50 (D100), K=1 serial: w1-tables.**
- **w1-tables (G1).** hvcc's `table`, `#X array` graphs (save-contents flag, `#A` records), `tabread`, `tabwrite` quoted op for op (pd2hv,
  `HvTable.c`, `HvControlTabread.c` / `HvControlTabwrite.c`, the generated C), then lowered with storage in the host-owned ctx state (STATE-ABI
  updated) in the static and timed paths; predicted set first, compare-bin + rc scan vs master. Targets: test_table, test_tabread, test_tabwrite,
  test_array, test_variable_args, test_tabwrite_hv_table, test_extern_table (≥ 4), test_array_long kept; test_poly / test_list_store2 stretch.
  One owner for the front end (array records), `control.rs`, `slice0.rs` and STATE-ABI, so K=1.

**Do NOT this cycle:** signal-rate table objects (`tabread~` / `tabwrite~` / `tabplay~` / `tabosc4~`), host access APIs for `@hv_table` beyond
what a vector's trace needs, S5 (D3, per-canvas ordinals, signal sub-patches) beyond what a target strictly needs, GUI atoms (`floatatom`,
`hradio`, `vsl`: test_float, test_gui, test_gui_send_receive), `snapshot~` / `threshold~` (test_inlet, test_threshold), the clang-style CLI (D57,
B57), IR opt / fast-math (B22), > 2 output channels (B28), B-OP1, B55, B58.

*(Cycle-48/49 focus — DONE + ACCEPTED: B50 / B48 / B51 (cycle 48); B-OP3 S6 + several loadbangs + `symbol` + `$` labels (cycle 49): 86 run
vectors.)*

*(Cycle-47 focus — DONE + ACCEPTED: the tree front end live in `Compat::Hvcc` (S3 + S4, D1 / D2 fixed, user-abstraction guard); stripnote /
random / makenote / tgl / the empty box + the expect-error row kind (80 run vectors + 5 expect rows).)*

*(Cycle-46 focus — DONE + ACCEPTED: the run-time ctx control queue (test_metro / test_line, 74 vectors total; 7 refusals retired, 9 new; long
renders vs hvcc); B-OP3 S2 — the canvas tree + `Compat::Pdparse` adapter, 769 files different 0, B47 portable driver.)*

*(Cycle-45 focus — DONE + ACCEPTED: the static timed class lowered (test_delay / test_pipe / test_timer, 72 vectors total; 7 refusals retired,
13 new); B-OP3 S1 — DESIGN-parser + the `pdlex` tokenizer prototype.)*

*(Cycle-44 focus — DONE + ACCEPTED: the `list` family + `pack` symbol slots + `until` (9 vectors, 69 total); the timed control model (6/6 timed
vectors + probes line-exact, gated in `model`) + DESIGN-control-timed.)*

*(Cycle-43 focus — DONE + ACCEPTED: B-OP2 + B35 dead-path removal + CLI hygiene; value / routing / conversion objects (18 vectors, 60 total).)*

*(Cycle-42 focus — DONE + ACCEPTED: the rest of ControlBinop + ControlUnop (27 vectors, 42 total); B38 signal-rate `osc~` frequency.)*

*(Cycle-41 focus below — DONE + ACCEPTED: `__log2~f` + `ftom~`/`powtodb~`/`rmstodb~`; `,`/`;`/`s`/`r` + control sub-patches, 15 vectors.)*

**`__log2~f` signal breadth + the message layer (`,` / `;` / `s` / `r`) — cycle 41 (D81), K=2 parallel: w1-log2 ‖ w2-ctlmsg.**
- **w1-log2 (G1 signal breadth, B33).** Implement `docs/DESIGN-log2.md` §3 exactly: a `__log2~f` op = `call float @logf(x)` (a real libm call, NOT an
  LLVM intrinsic that the backend may expand; no fast-math) × `0x3FB8AA3B` (1.442695040888963f) in f32; `ftom~` / `powtodb~` / `rmstodb~` expanded
  from hvcc's `libs/pd` bodies so hvcc's mul+add→fma fusion reproduces. Render + ctx, three targets. The 3 `herr38_e0{3,4,5}` refusal rows replaced
  under NEW diagnostics (B26). Probes incl. inputs ≤ 0, denormals, ±inf, NaN-producing inputs (B30 scores them), × 4 geometries vs both oracles.
  Gates the print + signal probes B36 made sweepable (w2-c40 q1/q2/q3b/q4, w1-c39 p3) and judge k6 into `harness/corpus.txt`. ARM newlib `logf`
  agreement: measure if a host-runnable newlib build is reachable inside the container, else state UNKNOWN (R15; no workaround — operator rule).
- **w2-ctlmsg (G1 control half, B19 third step, B37).** Op for op from hvcc (`PdMessageObject.py` / `HLangMessage` / `ControlMessage.c`
  `msg_*` + `cMsg_onMessage`, `ControlSend.c` / `ControlReceive.c`, the generated C of each target test — in WHAT order a `,` sequence, a `;` remote
  send and several `r` of one name are called): message `,` sequencing and `$N` per part; `;` remote sends to internal receivers or to nowhere (host);
  internal `s name`/`send name` → `r name`/`receive name` buses at the loadbang instant (receiver order read from hvcc, proven by discriminating
  probes). Targets: test_msg, test_msg_remote_args, test_remote_msg (+ test_send_receive iff its `pd subpatch` needs no new parser work). B37: refuse a
  control object connected to its own inlet. Must keep EVERY `harness/corpus-errors.txt` row green WITHOUT editing that file (it is w1's): a `,`/`;`
  message reached from a `del` dispatch or feeding a signal-message target stays refused with the existing text (`herr35_h14_comma`), an `r` with no
  internal sender stays "runtime / host input" (`herr35_h04_host_r`, `herr39_e02_print_host_r`). New refusals → an `expect=error` corpus in its
  evidence dir.

**Do NOT this cycle:** a runtime message queue / host message input, `metro` / periodic schedules, `del`-dispatched prints / binops / messages,
abstractions + `declare` (test_loadbang, test_declare), comparison / unop / value objects (`f`, `i`, `sel`, `route`, `pack`), tables, `env~`, `adc~`,
> 2 output channels (B28), the SIMD `__log2~f` approximations, IR opt / fast-math (B22), public CLI changes (D57, B35).

---

*(Cycle-40 focus below — DONE + ACCEPTED: control fan-out + `+ - * /` `div`, 11 control vectors; B34; B36; B33 characterised.)*

**Control fan-out + control binops (G1 control half) and the print/log2 enablers — cycle 40 (D79), K=2 parallel: w1-ctlbinop ‖ w2-shimlog2.**
- **w1-ctlbinop (G1: the next `tests/pd/control` vectors, DESIGN-control-runtime §4 targets 5 + 9).** Op for op from hvcc (`ControlBinop.py` /
  `HvControlBinop.c`, `HLangBinop`, the message-connection order hv2ir emits for an outlet with several receivers — read the generated C): (a) control
  FAN-OUT from one outlet to several inlets in hvcc's exact order (today a hard error, judge j3) — lift only if the order is read from hvcc's C and
  proven on probes whose traces discriminate the order; (b) control binops `+ - * /` (left hot / right cold, a list into the left inlet splitting to
  both, symbol input behaviour as hvcc, division by zero as hvcc, f32 arithmetic) folded into the static loadbang schedule; (c) test_empty_patch /
  test_hanging_binop (an empty trace; a patch with no `dac~` and no `print` renders silent stereo or is refused — whichever hvcc's framework implies,
  stated). Targets: test_add, test_subtract, test_multiply, test_divide (+ test_div iff `div` is the same machinery), test_empty_patch,
  test_hanging_binop. (d) B34: refuse `inf`/`nan` creation-arg TEXT (new diagnostic, `expect=error` rows; numeric overflow stays accepted).
  (e) gate the judge's cycle-39 probes: k4 + m1 into `harness/corpus.txt`, j1 + j2 into `ctlvec-pdlang`. w1 owns `Project/`, the 3 corpora, the control
  runner + its self-tests, `ci/run.sh` + `ci/README.md`, `docs/STATE-ABI.md`, `docs/DESIGN-control-runtime.md`.
- **w2-shimlog2 (G5 + G1 enablers, NO `Project/`).** (a) B36: `pdlang_host_print` defined in the four signal shims (render + ctx, native + wasm) so a
  print + signal patch links and its AUDIO is swept; every committed ref (incl. the not-gated linked `.o`/`.wasm`) and every row byte-identical;
  print + signal probes swept in w2's evidence corpus at 4 geometries. (b) B33: read and quote hvcc's `__log2~f` (every SIMD flavour + the scalar
  path the oracle builds use), state exactly what the lowering must emit for `ftom~` / `powtodb~` / `rmstodb~`, in a NEW `docs/DESIGN-log2.md`
  (+ a measured libm-vs-approximation finding if it calls libm, R15).

**Do NOT this cycle:** a runtime message queue / host message input, `metro` / periodic schedules, `del`-dispatched prints, comparison / unop /
value objects (`f`, `i`, `sel`, `route`, `pack`), `s`/`r` control buses, tables, `env~`, `adc~`, > 2 output channels (B28), lowering `__log2~f`
(B33 is characterisation only), IR opt / fast-math (B22), public CLI changes (D57, B35).

---

*(Cycle-39 focus below — DONE + ACCEPTED: `print` + 4 control vectors; sweep.py B30/B31; B29 characterised.)*

**The first control OUTPUT (`print`) + harness exactness — cycle 39 (D77), K=2 parallel: w1-print ‖ w2-sweepfix.**
- **w1-print (G1 control half: pdlang's first `tests/pd/control` vectors).** DESIGN-control-runtime §4's smallest step, op for op from hvcc
  (`HLangPrint.py`, `ControlPrint.py`, `HvControlPrint.c`, `HvMessage.c` `msg_toString`, the test template): `CtlOp::Print { label, atoms }` in the
  static schedule (bang / f32 / symbol constant atoms; symbols ONLY where they reach a `print`); a `pdlang_host_print(ctx, label, ts_samples, atoms, n)`
  IMPORT emitted only by modules that contain `print` (additive ABI, D48/D62); bare `t` (= `t b b`) and `t a`; a patch with `print` and no `dac~`
  renders silent stereo. A `harness/pdlang_print_shim.c` with hvcc's exact text, and a `--pdlang BIN` leg in `harness/control_vectors.py`: trace vs
  golden AND vs hvcc `HV_SIMD_NONE`, native AND wasm. Targets: test_width, test_print, test_trigger, test_naked_dollar + fresh print probes. Lifts
  `herr35_h03_print` (B26: w1 owns `corpus-errors.txt` and replaces that row in the same branch). Gated in `full` as a fast `ctlvec-pdlang` step.
  Also gates the judge's cycle-38 probes k1, k2, k3, k5 into `harness/corpus.txt` (k4 waits for B30).
- **w2-sweepfix (G5 harness exactness, `harness/sweep.py` + `harness/test_sweep.py` only).** (a) B30: a pdlang render that is bit-identical to
  the oracle scores inf even when it contains ±inf/NaN; non-identical non-finite samples FAIL (never silently pass); finite-sample SNR unchanged.
  (b) B31: decide the fma-count rule for dead send chains (`throw~`/`s~` with no reader) from hvcc's generated C; implement it only if unambiguous.
  (c) B29: characterise out-of-f32-range / non-finite creation args (`1e39`, `-1e39`, `3.4028236e38`, `1e-46`, `inf`/`nan` text) per object
  against hvcc (findings + a table; no `Project/` change). Every existing row's verdict and table line unchanged (old-vs-new identity on the 190-row corpus).

**Do NOT this cycle:** a runtime message queue / host message input, `metro` / periodic schedules, value objects (`f`, `+`, `sel`, `route`) beyond
what the 4 target tests fold, control fan-out from one outlet to several inlets (DESIGN §5 unknown), tables, `env~`, `adc~`, > 2 output channels
(B28), `__log2~f` (B33), IR opt / fast-math (B22), public CLI changes (D57).

---

*(Cycle-38 focus below — DONE + ACCEPTED: throw~/catch~, samphold~, mtof~/dbtopow~/dbtorms~; tests/pd/control oracle + DESIGN-control-runtime.)*

**Signal breadth + the control-vector oracle — cycle 38 (D75), K=2 parallel: w1-sigbr ‖ w2-ctlvec.**
- **w1-sigbr (G1 breadth, signal only).** Lower, op for op from hvcc (`PdParser.py` / `PdSendObject.py` / `PdReceiveObject.py`, `libs/pd/*.pd`, the
  generated C): (a) `throw~` / `catch~` (hvcc's `thrwctch_sig_` bus: many throws summed into one catch, file-order schedule as for `s~`/`r~`);
  (b) `samphold~` (`__samphold~f` + `__del1~f` + `__lt~f`); (c) as many of the `mtof~`-family unop abstractions (`mtof~`, `ftom~`, `dbtopow~`,
  `dbtorms~`, `powtodb~`, `rmstodb~`) as it can PROVE, over already-lowered primitives. Creation args via `arg_f32` (B27). Render + ctx, three
  targets; every existing patch byte-identical (`--compare-bin`); new probes + refusals land in the gated corpora in the SAME branch (w1 owns them).
- **w2-ctlvec (G1 control half, model + oracle, no `Project/`).** `harness/control_vectors.py`: build + run hvcc on each `tests/pd/control/*.pd` exactly as
  `tests/framework/base_control.py` does (template main, `num_iterations`), compare its print trace with the `.golden.txt` (hvcc self-check), and
  record per test the objects it uses. `docs/DESIGN-control-runtime.md`: the inventory (which tests are loadbang-only static graphs, which need
  runtime time — `metro`/`del` re-triggers —, which need value/list/symbol objects), a dependency-ordered target list, and a design for pdlang's
  `print` output (host callback / ABI proposal, same `[@ t] name: value` text) and runtime message dispatch, with the smallest first lowering step.

**Do NOT this cycle:** `Project/` control changes (w2 designs only), lifting any existing refusal, tables, `env~`, `adc~`, > 2 output channels (B28),
IR opt / fast-math (B22), public CLI changes (D57).

---

*(Cycle-37 focus below — DONE + ACCEPTED: B27 creation args as hvcc's C float literal; cycle-36 probes/refusals gated; inexact report.)*

**Exact creation args + gating cycle 36 — cycle 37 (D73), K=2 parallel: w1-argexact ‖ w2-gate36.**
- **w1-argexact (G1 bit-exactness, B27).** For EVERY object pdlang lowers, find where a creation argument (and a message float) becomes f32 math and
  make it exactly hvcc's: read hvcc's generated C for a fractional-arg patch of that object (is the arg an f32 literal `440.1f`, a double, a value
  computed in Python and printed?) and match type, rounding and operation order. `osc~ 440.1` (90.85 dB, 47 723 differing) must become 0 differing.
  `--compare-bin` vs the cycle-37 base: every patch whose bytes move must carry a non-f32-exact arg AND be 0 differing vs both oracles after; committed
  render refs unchanged; no existing diagnostic reworded (B26).
- **w2-gate36 (G5).** w1-dacargs' 14 probes + w1's f1 finding + judge r1–r6 into `harness/corpus.txt`; w1-dacargs' 12 refusals + judge re1–re3 into
  `corpus-errors.txt`; ≥ 2 negative rows (a swapped dac~ map, a perturbed osc~ message) + 1 identity; a NON-gating `inexact` summary in `sweep.py`
  (every passing row with any non-zero differing / extra-channel count, so a bit-exactness regression is visible without changing the C1 bar); B20 measure.

**Do NOT this cycle:** a runtime message queue / host message input (B19), `metro`, value objects (`f`, `+`, `sel`, `route`), lifting ANY existing
refusal (each has a gated `sweep-err` row), > 2 output channels (B28), tables, `env~`, IR opt / fast-math (B22), public CLI changes (D57).

---

*(Cycle-36 focus below — DONE + ACCEPTED: dac~ channel args (B24) + sig~/osc~ messages; mono layout in sweep.py, control rows gated.)*

**Control breadth + gating the control layer — cycle 36 (D71), K=2 parallel: w1-dacargs ‖ w2-ctlcorpus.**
- **w1-dacargs (G1, B24 + breadth).** (a) `dac~` channel arguments exactly as hvcc `HLangDac.reduce()`: inlet i → output channel `args[i] − 1`, no
  args = `1 2`; channels outside 1..2 (pdlang's fixed stereo shims), non-numeric args and any shape not proven against hvcc (e.g. `dac~ 1 1`) are
  hard errors. (b) Extend the static loadbang schedule (`ControlPlan`) to two more message targets, each op for op from hvcc's HLang/IR source +
  generated C: `sig~` (float into inlet 0 sets the value) and `osc~` (float into inlet 0 = frequency, into inlet 1 = phase). Render + ctx, three
  targets, additive ctx layout, every pre-existing AND every cycle-35 control patch byte-identical (`--compare-bin`), no EXISTING diagnostic
  reworded (B26).
- **w2-ctlcorpus (G5).** `sweep.py` compares a 1-channel hvcc render with pdlang's left channel and requires pdlang's other channel to be all `+0.0`
  bits (native + wasm, render + ctx; self-tests); then the gated corpus gets the verbatim test-line / test-phasor-signal / test-phasor-control (hvcc
  files as-is), the 7 cycle-33 model probes and judge q1–q4; `corpus-errors.txt` gets w1-line's 18 refused shapes + judge qe1; `corpus-negative.txt`
  gets ≥ 2 control rows (`=>` a perturbed `del` / ramp time) that must fail. B20: measure the gated leg; if > ~240 s try `--jobs 8` (16-core host) and
  report; no coverage cut without the judge.

**Do NOT this cycle:** a runtime message queue / host message input (B19), `metro`, value objects (`f`, `+`, `sel`, `route`), tables, `env~`,
runtime filter-coefficient messages (B13), IR opt / fast-math (B22), public CLI / diagnostic-format changes (D57).

---

*(Cycle-35 focus below — DONE + ACCEPTED: static loadbang schedule + `line~` + `phasor~` inlets; B21; `expect=error` + `sweep-err`; corpus 123 rows.)*

**Control lowering + gate hardening — cycle 35 (D69), K=2 parallel: w1-line ‖ w2-sweepfix.**
- **w1-line (G1 breadth, R26).** Lower DESIGN-control §3's static subset: parse `loadbang`, `#X msg` (floats, `$N`, `stop`), `t` (`a`/`b`/`f`),
  `del <ms>`; walk the control graph at compile time into an event table (depth-first, `t` right-to-left); offsets in `pdlang_init` (f64,
  sr-dependent, like the delay sizing); per-sample event application then hvcc's `line~` kernel and `phasor~` frequency/phase inlets, render AND
  ctx, three targets; every §5 shape a hard error. Targets: verbatim `test-line.pd`, `test-phasor-signal.pd`, `test-phasor-control.pd` (10th–12th
  verbatim) and the cycle-33 model probes, 0 differing vs both oracles AND == `control_model.py`. ctx layout additive; every pre-existing corpus
  patch byte-identical (`--compare-bin`).
- **w2-sweepfix (G5).** B21 (ARM `vfma` check vs a constant-folded fma), an `expect=error` corpus mark so the judges' hard-error probes become a CI
  tier instead of a hand check, and the cycle-34 dac~ probes (w1-outfix o1–o6, judge k1/k2/k3/k5) into the gated corpus; measure the gated leg
  (B20 trigger ~240 s).

**Do NOT this cycle:** a runtime message queue / host message input (B19), `metro`, value objects (`f`, `+`, `sel`, `route`), tables, runtime
filter-coefficient messages (B13), IR opt / fast-math (B22 stays parked), public CLI changes (D57).

---

*(Cycle-34 focus below — DONE + ACCEPTED: dac~ accumulation (R27) + render-loop alloca hoist (B3); corpus 111 rows + sweep-neg + model tiers.)*

**Output exactness + verification breadth — cycle 34 (D67), K=2 parallel: w1-outfix ‖ w2-corpus.**
- **w1-outfix (G1 bit-exactness, R27 + B3).** (a) Lower every `dac~` channel as hvcc does: `O = 0.0f`, then `O = s + O` for each signal into that
  channel in hvcc's order — render AND ctx, three targets (no fast-math, so LLVM keeps `fadd x, +0.0`). (b) Hoist the per-block `alloca` of
  `pdlang_render` (patch-less + graph-walk) to the entry block (B3/R23). ONE re-baseline of the committed render refs, with the IR diff classified
  (only these two changes). Proven by the whole corpus at 0 differing, judge j22 600 → 0, the w1-delay wasm 48000/1/9000 overflow gone, bench re-timed.
- **w2-corpus (G5).** Put w1-vd's 10 probes and the judge's j20–j24 into `harness/corpus.txt`; a committed negative corpus that `ci/run.sh`
  runs and requires to FAIL exactly on its named rows; a `ci/run.sh model` tier running `harness/delay_model.py --emcc` and
  `harness/control_model.py` (verbatim patches); gate the model tier in `full` only if it adds ≤ ~30 s.

**Do NOT this cycle:** `line~` / message lowering (cycle 35, after the re-baseline), runtime messages (B13), B15/B18/B19, tables, IR opt /
fast-math, public CLI changes (D57).

---

*(Cycle-33 focus below — DONE + ACCEPTED: vd~/delread4~; sweep geometry + gated quick sweep; the control model + design note.)*

**Breadth + gate + control design — cycle 33 (D65), K=3 parallel: w1-vd ‖ w2-sweep2 ‖ w3-ctlmodel.**
- **w1-vd (G1 breadth, B14).** Lower `vd~ <name>` / `delread4~ <name>` (hvcc `libs/pd/vd~.pd`, `delread4~.pd`): signal delay time in ms →
  samples, clamp to `[0, size-1]` (per the abstraction's `min~`/`max~`), floor + int cast, wrapped table index, two `__tabread~if` reads and
  linear interpolation, reading the existing `delwrite~` ring (cycle 32). Every op in hvcc's order (the abstraction's `-~`, `+~`, `__and~f`,
  `__lt~f`, `__cast~fi`, `__add~i`, `__var_k~*`), proven against both oracles. Verbatim `test-vd.pd` reads a bare `table del-name 1024`: support it
  only if a zero-filled named table is trivial, else hard error and say so.
- **w2-sweep2 (G5, R14).** `harness/sweep.py --geom SR:BS:BLOCKS` (native AND wasm — the wasm shims get `#ifndef` geometry defaults, bytes
  unchanged), `--ctx-partition`, the cycle-32 delay probes + judge j15–j19 in the corpus, `ci/run.sh sweep <args>` keeps its default `--jobs`, and
  **the sweep in `--quick` form GATES `ci/run.sh full`** if its wall time is ≤ ~180 s (else report and leave it out).
- **w3-ctlmodel (R26, design, no `Project/`).** Like cycle 31's delay model: read hvcc's control objects and generated C for `test-line.pd` and
  `test-phasor-signal.pd`, build `harness/control_model.py` that reproduces seed-free hvcc renders with 0 differing samples (native + emcc) at ≥ 3
  geometries, and write `docs/DESIGN-control.md`: message ordering (`t` right-to-left), `del` timing → sample offset (block quantisation?),
  `line~` ramp arithmetic in float32, and whether a loadbang-only control graph can be compiled to a STATIC event schedule (no runtime queue).

**Do NOT this cycle:** a runtime message scheduler in `Project/`, `line~` lowering (cycle 34 at the earliest, from w3's note), runtime filter-coefficient
messages (B13), tables beyond the optional zero `table`, IR opt / fast-math, public CLI changes (D57), BACKLOG B3 (cycle 34)/B7/B8/B9/B10/B11/B15–B17.

---

*(Cycle-32 focus below — DONE + ACCEPTED: delwrite~/delread~ fixed delay; the committed sweep.)*

**Breadth — cycle 32 (D63), K=2 parallel: w1-delay ‖ w2-sweep.**
- **w1-delay (G1 breadth, R25).** Lower `delwrite~ <name> <ms>` / `delread~ <name> <ms>` with FIXED delay exactly as `docs/DESIGN-delay.md` §4:
  one ring buffer per table, init-time float32 sizing chain (§1), per-sample write/read heads with wrap, the measured `trunc(D)==size` quirk,
  and the writer/reader order taken from hvcc's signal schedule (no edge links them — the cycle-23 `s~`/`r~` precedent). ctx ABI Option A
  (§5, additive): capacity for a compile-time max sr (internal emit option, defaults 96000 native/wasm, 48000 thumbv7em), new
  `int32_t pdlang_ctx_max_sr(void)`, `pdlang_ctx_size()` unchanged in meaning. Buffer in the ctx / entry block, never an in-loop alloca (R23).
  Hard errors: messages into `delread~`, read ms > write ms, reader without writer, two writers on one name, `vd~`/`delread4~`, non-constant ms.
  Target: hvcc VERBATIM `test-delwrite.pd` (the 8th verbatim signal test).
- **w2-sweep (G5, R14, BACKLOG B12).** Turn the judges' per-cycle sweep scripts into committed tooling: `harness/sweep.py` (every anchor and
  probe × native/wasm/ARM × mul/ctx, both oracles, fma/fast-math/link checks, differing counts, non-zero exit on any failure, optional
  old-vs-new binary byte-identity) + a corpus manifest + a `ci/run.sh sweep` tier (NOT added to `full` this cycle; the judge decides).

**Do NOT this cycle:** control objects / a general message scheduler, `vd~` (B14), runtime filter-coefficient messages (B13), `line~`, tables,
IR opt / fast-math, public CLI changes (D57), BACKLOG B3/B7/B8/B9/B10/B11.

---

*(Cycle-31 focus below — DONE + ACCEPTED: biquad~/cpole~/czero~/czero_rev~; the delay model + design note.)*

**Breadth resumes — cycle 31 (D61), K=2 parallel: w1-cfilt ‖ w2-delay-model.**
- **w1-cfilt (G1 breadth).** Four signal-only composites in hvcc dependency order, each over internals pdlang already has or one small new
  internal: `biquad~ <fb1> <fb2> <ff1> <ff2> <ff3>` (hvcc `libs/pd/biquad~.pd` → internal `biquad` with creation-arg coefficients and its `* -1`
  sign flips — the cycle-22 `Signal::Biquad`), `cpole~` / `czero~` / `czero_rev~` (hvcc complex one-pole/zero composites; read their `.pd`
  bodies and the generated C, do NOT guess the real/imag inlet order). Render + ctx, native + wasm (emcc oracle) + ARM link. Messages into the
  control inlets (e.g. a `biquad~` coefficient list) are hard errors, like every other object.
- **w2-delay-model (G1 design; no `Project/` change).** hvcc's `delwrite~`/`delread~` are NOT pure signal objects: the generated C for the verbatim
  `test-delwrite.pd` uses a table (`hTable`, size from `sr · ms / 1000`), `__tabwrite~f` / `__tabread~f` heads, a `cTabhead`, and four
  `cDelay` control timers that re-trigger the read head and `mirror` the table. pdlang has no runtime control scheduler. w2 builds a
  sample-exact model (Python, new files only) of what hvcc's render does on `test-delwrite.pd`, proves it against the seed-pinned native hvcc
  render (differing samples counted), and writes `docs/DESIGN-delay.md`: the minimal pdlang machinery (static timer schedule vs runtime timers),
  how the sr-dependent buffer fits the ctx ABI (R25), and the cycle-32 task. The judge decides the implementation from that note.

**Do NOT this cycle:** control objects / a general message scheduler, `line~` / `vd~` / tables (need the same machinery — after D-delay),
IR opt / fast-math, CLI changes (D57), BACKLOG B3/B7/B8/B9/B10/B11/B12.

---

*(Cycle-30 focus below — DONE + ACCEPTED: emcc in the container, CI wasm leg on the emcc oracle, B5.)*

**Toolchain part 2 + wasm oracle switch — cycle 30 (D58), K=1: w1-wasm-reproof (BACKLOG B6 part 2, B5).**
- **emcc INTO the container (G5).** The D54 oracle today runs `docker run owlprogram:develop` from the HOST; CI runs INSIDE `pdlang-ci`, so it
  cannot reach it (no docker-in-docker). Pin emcc 6.0.13 into `ci/Dockerfile` (emsdk at an exact commit / release, checksummed; NOT copied from
  the local-only `owlprogram:develop` image, which has no registry digest) and give `harness/emcc_oracle.py` an in-container mode. Prove the
  in-container emcc renders == the `owlprogram:develop` emcc renders (0 differing samples) on the cycle-29 oracle set before trusting it.
- **CI wasm leg on the emcc oracle (G1 wasm, C1 per-target).** `ci/run.sh full` scores the test-osc wasm candidate against hvcc-on-emcc and still
  prints the native-hvcc number as the secondary (transition) line.
- **B5 — remove `Project/src/wasmfma.rs` iff wasi-sdk-34 `fmaf` is correctly rounded.** Measure first (operator's triple set
  `harness/evidence/operator-emcc-fmaf/` + the two rust-lang/libm#263 triples) vs glibc; 0 mismatches → delete the helper, wasm fma goes back to
  `llvm.fma.f32` → libc `fmaf`, wasm refs re-baselined; any mismatch → keep it, characterise, backlog (operator core-library rule).
- **Re-prove EVERY wasm row once (C6, D54/D55).** 47 anchors × {mul-wasm, ctx-wasm} + the cycle-29 probes (k2_exp / k4_cos / judge j1–j5) vs the
  emcc oracle, native-hvcc beside each; the exp~ verdict that decides R21 / BACKLOG B1.

**Do NOT this cycle:** new Pd objects (breadth resumes cycle 31), BACKLOG B3/B7/B8/B9 work, IR opt / fast-math levers, CLI changes (D57: not
before the Phase-4 DevX baseline).

---

*(Cycle-29 focus below — DONE + ACCEPTED: container/LLVM 23 port + emcc oracle.)*

**Toolchain + oracle — cycle 29 (D56), K=2 parallel: w1-toolchain (B6 part 1) ‖ w2-emcc-oracle (D54).**
- **w1-toolchain (G2/G3/G5; operator High priority B6).** Root cause of the old pins is the AL2 host's glibc 2.26, so the route is a pinned build
  container (Dockerfile under `ci/`, base image pinned by digest) with a recent LLVM release, the `inkwell` version + feature flag that matches it,
  a recent wasi-sdk, wasmtime and ARM GNU toolchain, and gcc + Python ≥ 3.10 for the hvcc oracle. `ci/run.sh` runs inside it. pdlang is ported
  to the new inkwell API directly (opaque pointers etc.), no LLVM-11 compatibility layer. Every native parity row is RE-PROVEN (C6), not carried:
  all 47 anchors render + ctx vs hvcc inf dB in the container; refs re-baselined with the reason recorded; ARM 47 × 2 hard-float link. The wasm
  gate leg must stay green (test-osc), but the full wasm re-proof waits for cycle 30. `Project/src/wasmfma.rs` stays this cycle (B5 = cycle 30).
- **w2-emcc-oracle (G1 wasm leg / C1 per-target; D54).** New file `harness/emcc_oracle.py`: hvcc's generated C + the existing render driver built
  with emcc 6.0.13 from `owlprogram:develop` (pin the image digest), `-O2 -sSTANDALONE_WASM`, run under wasmtime, N builds, `snr_cluster` vs a
  pdlang wasm candidate with the same `--candidate` contract and geometry. Measured on test-osc, the 7 verbatim patches, an exp~ patch (B1) and a
  cos~ (fma) patch, with the native-hvcc number beside each so the switch is auditable. No edit to `harness.py` / `ci/run.sh` (CI switch = cycle 30).

**Do NOT this cycle:** new Pd objects (breadth resumes cycle 31), BACKLOG B1/B3/B4/B7 work, removing `wasmfma.rs`, IR opt / fast-math levers,
switching CI's wasm oracle.

---

*(Cycle-28 focus below — DONE + ACCEPTED: sqrt~ + rpole~/rzero~/rzero_rev~.)*

**Phase 3 — cycle 28 (D53), K=1: `sqrt~` + raw filters `rpole~` / `rzero~` / `rzero_rev~`.**
- **`sqrt~` (G1 breadth).** hvcc's `libs/pd/sqrt~.pd` is NOT `q8_sqrt~`: `__sqrt~f(x)` combined by `__and~f` with a `__gt~f(x, sig~ 0)` mask
  (so x ≤ 0 → 0, not NaN). Its `@hv_obj __gt~f` sub-canvas carries a vanilla fallback body (`min~`/`clip~`/`*~ 1e+37`/`+~ 1e-37`); what hvcc
  actually emits must be read from the generated C, incl. the mask's bit pattern under HV_SIMD_NONE.
- **`rpole~` / `rzero~` / `rzero_rev~` (G1 breadth, filter tier).** User-facing two-inlet objects (signal input, signal coefficient; a creation
  arg / float into the right inlet sets a constant coefficient — verify what hvcc does). pdlang's internal `RPole` (lop~) and fused `RZero`
  (hip~) take a constant; the user objects need a per-sample coefficient and their own state slot, render + ctx. hvcc kernels
  `__hv_rpole_f` / `__hv_rzero_f` / `__hv_rzero_rev_f` (HvMath.h / SignalRPole / SignalRZero). Feedback recurrences: serial, no fma unless hvcc's
  C has one.

**Do NOT this cycle:** BACKLOG B1–B4 (CR expf, wasm fma fast path, the R23 alloca hoist, ref re-baselines), `cpole~`/`czero~` (complex — next),
`biquad~`, control-rate, delays/tables, `line~`, `expr` (D26), IR opt / fast-math / LLVM bump (D28), edits to `ci/run.sh` /
`harness/harness.py` / `harness/*.sh` / existing shims.

---

*(Cycle-27 focus below — DONE + ACCEPTED: unops + cos~ ‖ R20 wasm CR fma.)*

**Phase 3 — cycle 27 (D51), K=2 parallel: SignalMath unary breadth ‖ R20 correctly-rounded wasm fma.**
- **w1-unops (G1 breadth, G4 transcendental category).** hvcc's pd2hv `libs/pd/abs~.pd`, `exp~.pd`, `q8_sqrt~.pd` are one-object
  abstractions `pd @hv_obj __abs~f` / `__exp~f` / `__sqrt~f` (SignalMath unary; HV_SIMD_NONE = `fabsf` / `expf` / `sqrtf`, HvUtils.h:251-253,
  HvMath.h). Lower them in the graph-walk (render + ctx) as `llvm.fabs.f32` / `llvm.exp.f32` (→ target libm `expf`) / `llvm.sqrt.f32` — ONLY
  after reading the generated C for each. Then `cos~` (`libs/pd/cos~.pd`, 55 lines: `wrap~ → -~ 0.5 → abs~ → -~ 0.25 → *~ 6.28319 →` an odd
  polynomial of `*~`/`+~`) as a composite — its hvcc body is exactly the `*~ → +~` shape cycle 26 fuses, so it is the first REAL workload for
  `FmaPlan` inside an abstraction. Verify the fma count against hvcc's generated C. `exp~` is the first per-SAMPLE libm transcendental on the
  wasm path (R15 widened from init-time to per-sample): measure, do not assume.
- **w2-wasmfma (R20, G1 wasm bit-identity).** wasi-sdk-12's `fmaf` (musl, double-based, halfway fix-up depends on `fesetround`, absent on
  wasm) differs from glibc's correctly-rounded `fmaf` by 1 ulp on near-halfway triples (worker 787,425 / 2e6 on its distribution; judge
  7,811 / 2e6 on a different one). Every `llvm.fma.f32` in a wasm32 object (osc~ since Slice 0, plus every cycle-26 fusion) lowers to it.
  Make pdlang's wasm32 objects self-sufficient: before wasm32 codegen, replace `llvm.fma.f32` with an internal, correctly-rounded
  implementation emitted in IR (e.g. exact double product + TwoSum + round-to-odd, then one f64→f32 rounding), wasm32 only; native and ARM
  bytes untouched; bit-exact vs glibc `fmaf` on ≥1e7 triples incl. near-halfway, measured under wasmtime. Re-baseline the wasm refs
  deliberately.

**Do NOT this cycle:** control-rate, delays/tables, `line~`, `expr` (D26), IR opt / fast-math flags / LLVM bump (D28), libpd (D27),
edits to `ci/run.sh`/`harness/harness.py`/`harness/*.sh`/existing shims, `sqrt~` (its hvcc body uses `__and~f` masks — separate step).

---

*(Cycle-26 focus below — DONE + ACCEPTED: R16 fma_replacement.)*

**Phase 3 — cycle 26 (D50), K=1: R16 — mirror hvcc's `fma_replacement` bit-exactly.**
hvcc (`hv2ir/HeavyGraph.py:693-741`, run AFTER `cascade_expansion` at :455/:459, recursing into subgraphs) replaces a `__mul~f` with exactly
one connection on EACH inlet and exactly one outlet connection, whose single destination is an `__add~f` (either inlet) or an `__sub~f` (inlet
0 only) that itself has exactly one connection on each inlet and ≥1 outlet connection, by `__fma~f` (a·b + c) / `__fms~f`. pdlang emits
`fmul` + `fadd`/`fsub` (two roundings). Because cycle 25's fan-in now builds `__add~f` chains, any `*~` feeding a fan-in is a candidate (judge
cycle 25: 154.43 dB). The worker must establish from hvcc source AND generated C: which pdlang shapes are `__mul~f` with two connected inlets
(a scalar-arg `*~ k` — does HLangBinop give it a constant connection on inlet 1 or a `__mul_k~f` that never fuses?), what `__hv_fma_f` /
`__hv_fms_f` are under HV_SIMD_NONE (`fmaf(a,b,c)` / `fmaf(a,b,-c)`?), and how a fan-in fold interacts (`cascade_expansion` runs first, so the
LAST add of a chain or an inner one may fuse). Emit `llvm.fma.f32` (an explicit intrinsic, not a fast-math flag — C2-clean) only on verified
shapes; wasm32 lowers it to wasi-libc `fmaf` (check it is a correctly-rounded fused op). Deliberate IR change on matching anchors only,
every other anchor byte-identical; render + ctx; ARM uses the FPv4 `vfma.f32` (check).

**Do NOT this cycle:** new objects, delays/tables (`delwrite~`/`delread~` need hvcc's table `resize` + `__delay` control messages at loadbang —
a control-rate design step), control-rate, `expr` (D26), IR opt / fast-math flags / LLVM bump (D28), libpd (D27), retiring `pdlang_render`,
edits to `ci/run.sh`/`harness/harness.py`/`harness/*.sh`/existing shims.

**Looking ahead (judge note, not a commitment).** (a) a control-rate scheduler (loadbang, msg, `t`, `del`, `line~`) — prerequisite for
test-line, test-phasor-control/-signal AND for `delwrite~`'s loadbang-time table resize; (b) `delwrite~`/`delread~` on the ctx ABI (an
sr-dependent buffer: `pdlang_ctx_size()` has no sr argument today — an ABI decision for the judge before that cycle); (c) an OWL RUN of the ctx
module (operator: D16).

---

*(Cycle-25 focus below — DONE + ACCEPTED: fan-in ‖ ARM ABI.)*

**Phase 3 — cycle 25 (D49), K=2 parallel: correctness gap R18 ‖ ARM ABI R17.**
- **w1-fanin (R18, G1).** Pd sums every signal connection into one inlet; hvcc makes it explicit in `HeavyGraph.cascade_expansion`
  (left-fold chain of `__add~f`: `((c0 + c1) + c2) + …` in `inlet_connections` order) plus its own paths for `dac~` (`HLangDac`) and the
  binop identity reductions (`HLangBinop`: `+~ 0`/`*~ 1` with >1 left-inlet edge → one `__add~f`). pdlang's lowering does
  `edges.iter().find(..)` per inlet and silently drops every edge after the first (judge cycle 24: dac~ fan-in 6.01 dB, `*~ 0.5` 3.97 dB,
  lop~ 3.05–4.05 dB, hip~ 0.17 dB). Implement the implicit sum for EVERY signal inlet of every supported object (and the `s~` send inlet if
  hvcc's C confirms it), with the summation ORDER taken from hvcc's GENERATED C for 3+ edges in non-file order; anything not verified →
  hard error, never a silent drop. Both ABIs (render + ctx). Every anchor's IR byte-identical (no anchor has fan-in).
- **w2-arm-abi (R17, G2/OWL).** thumbv7em objects must use the AAPCS-VFP (hard-float) calling convention and only FPv4-SP-D16
  instructions (no `.f64`, no `d16–d31`); f64 init math becomes libgcc `__aeabi_d*` calls. Re-baseline `harness/evidence/pdlang_render_arm.*`
  deliberately; link the render and ctx objects with `-mfloat-abi=hard -mfpu=fpv4-sp-d16`. No run (D16). Native/wasm bytes unchanged.

**Do NOT this cycle:** new objects, control-rate, control `s`/`r`, `throw~`/`catch~`, delays/tables, R16 fma fusion, `expr` (D26), IR opt /
fast-math / LLVM bump (D28), libpd (D27), retiring `pdlang_render`, edits to `ci/run.sh`/`harness/harness.py`/`harness/*.sh`/existing shims.

**Looking ahead (judge note, not a commitment).** (a) R16 fma fusion; (b) `delwrite~`/`delread~` (test-delwrite.pd) on the ctx ABI; (c) the
control-rate scheduler (test-line, test-phasor-control/-signal); (d) an OWL RUN of the ctx module once R17 is closed (needs operator: D16).

---

*(Cycle-24 focus below — DONE + ACCEPTED: the additive persistent-state ABI.)*

**Phase 3 — cycle 24: the R13 persistent-state ABI (D48), ADDITIVE.** Today every state cell (osc~/phasor~ phase, lop~/hip~ ym/x1,
bp~ biquad cells + coefficients, noise~ LCG state, s~/r~ var, and the k-rate init constants) is an `alloca` in the entry block of
`pdlang_render(out, sr, bs, nblk)`, which renders ALL blocks in one call. A real host (OWL firmware, a wasm AudioWorklet) calls a process
function per block. Cycle 24 adds, under a NEW subcommand `render-emit-ctx[-wasm]` (existing subcommands and their IR UNCHANGED):
`pdlang_ctx_size()` (bytes, i32), `pdlang_init(ctx, sr)` (all state zero/seed-initialised + every init-time constant computed exactly as now)
and `pdlang_process(ctx, out, n)` (one block of n samples into `[L n][R n]`), with state in a host-owned, pdlang-defined context layout.
Proof: for every anchor (all TEST_*_PD + 7 hvcc verbatim), the ctx path rendered block-by-block via NEW shims is BIT-IDENTICAL (`cmp` of the
.f32) to the whole-render path AND clusters inf dB vs hvcc native+wasm; also bit-identical under irregular block partitions (e.g. 1, 7, 64,
480 mixed), since pdlang is per-sample. The alloca path's IR stays byte-identical for every anchor (the refactor must not perturb it). K=1.

**Do NOT this cycle:** new objects, control `s`/`r`, `throw~`/`catch~`, delays/tables, control-rate objects, `expr` (D26), IR opt /
fast-math / LLVM bump (D28), libpd (D27), the R16 fma fusion (its own cycle — it intentionally changes anchor IR), retiring
`pdlang_render`, edits to `ci/run.sh`/`harness/harness.py`/`harness/*.sh`/the EXISTING render shims.

**Looking ahead (judge note, not a commitment).** After the ctx ABI: (a) R16 — match hvcc's `fma_replacement` (`[*~ ~f> +~]` → `fmaf`),
a deliberate anchor-IR change gated on inf dB; (b) `delwrite~`/`delread~` (test-delwrite.pd) on the ctx ABI; (c) the control-rate
scheduler (test-line, test-phasor-control/-signal). ARM: the ctx module is what an OWL RUN needs (D16 still descopes the run itself).

---

*(Cycle-23 focus below — DONE + ACCEPTED: signal `s~`/`r~`.)*

**Phase 3 breadth — cycle 23: signal `s~ <name>` / `r~ <name>` (D47); unblocks VERBATIM test-send_receive.pd.**
hvcc (judge-read 2026-10-28): `PdParser.py:817-823` → `PdSendObject`/`PdReceiveObject` (name prefixed `sndrcv_sig_`; an inlet edge into
`r~` is a hvcc error). `HeavyGraph.remap_send_receive`: one signal `s~` per name → a `__var~f` + `__varwrite~f` taking the s~'s input,
every `r~` → its own `__varread~f`; several `s~` → one var per send and per receive an `__add~f` of the reads; s~/r~ objects removed.
There is no graph edge between the write and the reads, so whether `r~` sees the CURRENT or PREVIOUS sample depends on hvcc's schedule
order in `process()` — the worker MUST establish it from `HvSignalVar.{h,c}` and the generated C (verbatim order AND reversed file
order) and implement exactly that: a pure alias if write-before-read, a centralised zero-init f32 slot if read-before-write. Feedback
loops, several s~, r~ without s~: implement only what is verified against hvcc's C, otherwise honest hard errors (never a hang). K=1.

**Do NOT this cycle:** control `s`/`r`, `throw~`/`catch~`, `value`, a general abstraction loader, real control-rate objects, new DSP
objects, `expr` (D26), IR opt / fast-math / LLVM bump (D28), libpd (D27), the R13 state-ABI refactor, edits to `ci/run.sh`/`harness/*.sh`/
render shims/`harness.py`.

**Looking ahead (judge note, not a commitment).** After s~/r~ the remaining verbatim signal tests need either control-rate messages
(test-line, test-phasor-control, test-phasor-signal: `line~`, `del`, `msg`, `t b b b` — a real control-rate scheduler, a new
capability) or delay/table buffers (test-delwrite, test-vd, test-tabwrite). R13's mitigation says the state-ABI cycle precedes
tables/delays; the judge expects to schedule it right after s~/r~, unless the operator prefers control-rate first.

---

*(Cycle-22 focus below — DONE + ACCEPTED: `bp~` over an internal biquad.)*

**Phase 3 breadth — cycle 22: `bp~ <fc> <q>` (D46) over an internal `Signal::Biquad`; unblocks VERBATIM test-bp.pd.**
hvcc's `bp~` is an abstraction (`pd2hv/libs/pd/bp~.pd`, judge-read 2026-10-28): `@hv_arg $1 fc float 22050`, `@hv_arg $2 q float 1`;
control `loadbang → t a a a` drives `samplerate~`, `f $1` (fc) and `f $2 → max 0.001` (q); `fc · 6.28319 / sr` = omega → `t a a a`;
`omega / q → min 1` = oneminusr → `t a a a` → `* -1 → + 1` = r, `cos(omega) · 2`, `r · (2cos)` = coef1, `pow 2 · -1` = coef2, and a
gain chain (`* 2`, `+`, `*`, `* -1`) — feeding `pd @hv_obj biquad` inlets 1..5 (control) with the signal on inlet 0. hvcc's
`HLangBiquad.reduce` turns that into `__biquad_k~f` (control coefficients); `HvSignalBiquad.h` HV_SIMD_NONE:
`y = b0·x + b1·xm1 + b2·xm2 − a1·ym1 − a2·ym2; xm2 = xm1; xm1 = x; ym2 = ym1; ym1 = y` (f32, left-to-right, NO fma).
The worker MUST map every bp~ wire to the biquad inlet it really feeds (which coefficient is b0/b1/b2/a1/a2 and their SIGNS),
verify the f32 evaluation order of the control chain, and verify how hvcc's control `cos`/`pow` are evaluated (which libm call,
any guard) against hvcc's GENERATED C for verbatim test-bp.pd — then fold them in Rust with the SAME function (`f32::cos` on this host
calls glibc `cosf`; prove bit-equality of the folded coefficients vs a C reference, do not assume it). Reuse noise~ + the seed pin
for test-bp.pd; prove separately on deterministic osc~/phasor~/sig~ inputs. K=1.

**Do NOT this cycle:** user-facing `biquad~` (its coefficients come from a message list, different shape), `vcf~`, `cpole~`/`rpole~`/
`rzero~` user-facing, runtime fc/q inlets (hard error), a general abstraction loader, real control-rate objects, `expr` (D26), IR opt /
fast-math / LLVM bump (D28), libpd (D27), the R13 state-ABI refactor, edits to `ci/run.sh`/`harness/*.sh`/render shims/`harness.py`.

---

*(Cycle-21 focus below — DONE + ACCEPTED: `noise~` + opt-in seed-pinned oracle.)*

**Phase 3 breadth — cycle 21: `noise~` (D45) with a SEED-PINNED hvcc oracle; unblocks verbatim test-noise/test-lop/test-hip.**
hvcc's `noise~` is an abstraction (`pd2hv/libs/pd/noise~.pd`, judge-read 2026-10-28): `loadbang → random 8.38861e+06 → msg $1 1 →
pd @hv_obj var 0 0 0 x` (an INT signal var); signal `var x → __mul~i (right = __var_k~i 16807) → __cast~if → __mul~f (right =
__var_k~f 4.65661e-10) → outlet~`, with `__mul~i` also feeding `vario x` (the state write-back), plus a control `inlet` "set state".
hvcc's `random` (`HLangRandom.reduce`) draws `seed = int(random.uniform(-2147483647, 2147483648))` from PYTHON's RNG at every
build; `HvControlRandom.c`: `state = seed!=0 ? seed : 1`; bang → `state = (u64)state·279470273 % 4294967291; f = (float)(state>>9)·
1.1920929e-7`. So hvcc noise~ output differs per build: the oracle needs an OPT-IN seed pin in `harness/harness.py` (e.g.
`random.seed(S)` in the generation script before `compile_dataflow`), with default behaviour byte-unchanged so ci/run.sh and every
existing anchor are unaffected. pdlang then needs the SAME effective seed through an explicit, documented mechanism (worker designs
it). The worker MUST verify the exact int/float semantics (`random` output scale in pd2hv, msg `$1 1`, int32 wrap of `__mul~i`,
`__cast~if`, whether the var update is pre- or post-multiply, loadbang timing vs sample 0) from hvcc's sources AND generated C.
Prove on hvcc's VERBATIM test-noise.pd, test-lop.pd, test-hip.pd plus fresh patches; discrimination = pdlang with a DIFFERENT seed →
sub-threshold. If seed-pinning or the semantics prove larger than one cycle, the honest deliverable is the pinned oracle + a
characterized noise~ (PARTIAL), not a fudge. K=1.

**Do NOT this cycle:** real control-rate objects beyond what folds into init constants (no user-facing `random`, no "set state"
inlet — hard error), user-facing `rzero~`/`rpole~`/`bp~`/`biquad~`/`vcf~`, a general abstraction loader, `expr` (D26), IR opt /
fast-math / LLVM bump (D28), libpd (D27), the R13 state-ABI refactor, edits to `ci/run.sh`/`harness/*.sh`/render shims.
`harness/harness.py` IS in scope (opt-in seed flag only), explicitly authorised by D45.

---

*(Cycle-20 focus below — DONE + ACCEPTED: `hip~` composite over RPole + internal one-sample delay.)*

**Phase 3 breadth — cycle 20: `hip~ <f>` (D44), the second filter; reuses RPole + a new internal one-sample delay.**
hvcc's `hip~` is an abstraction (`pd2hv/libs/pd/hip~.pd`, judge-read 2026-10-28; `#X text` lines count as objects):
`@hv_arg $1 fc float 0`; control `loadbang → t a a` (right fires first → `samplerate~` → `/` right inlet; left → `f $1`)
→ `max 1` → `* 6.28319` → `/ sr` → msg `1 $1` → `-` (= `1 − w`) → `clip 0 1` = c → `t a a` (right first → `+ 1` → `* 0.5` = gain
g → `*~` right; left → `* -1` → `sig~` → `__rpole~f` inlet 1, i.e. b = −c). Signal: `inlet~ → __rpole~f → rzero~ (right =
sig~ 1) → *~ g → outlet~`. `rzero~.pd` = `x − (__del1~f(x) · a)` with a = 1. So `y = x + c·y₋₁` (RPole, b = −c);
`z = y − y_prev` (Del1, zero-init); `out = z·g`, `g = (c+1)·0.5`. Note the coefficient ORDER differs from lop~
(`(max(fc,1)·6.28319)/sr`, not `fc·(6.28319/sr)`) — the worker MUST confirm from hvcc's generated C. Lower as a hardcoded
composite; reuse `Signal::RPole` with b = −c (no gain fold: the RPole input is the raw x); add an internal `Signal::Del1`/
rzero with its own zero-init f32 slot. Prove with constant-arg osc~/phasor~/sig~ patches (a DC `sig~ 1 → hip~ 100` step
decays to 0 — tests both inits), cascades, lop~→hip~ (band-pass by composition), no-arg `hip~` (fc 0 → max 1). K=1.

**Do NOT this cycle:** `noise~` (RNG-seed determinism study — its own cycle), user-facing `rzero~`/`rpole~`/`bp~`/`biquad~`/
`vcf~`, a general abstraction loader, real control-rate objects, `expr` (D26), IR opt / fast-math / LLVM bump (D28), libpd
(D27), the R13 state-ABI refactor (plan it, do not do it inside a breadth cycle), edits to `ci/run.sh`/`harness/*.sh`.

---

*(Cycle-19 focus below — DONE + ACCEPTED: `lop~` composite over the internal stateful RPole.)*

**Phase 3 breadth — cycle 19: `lop~ <f>` (D43), the first STATEFUL (recursive, per-sample feedback) kernel.**
hvcc's `lop~` is an abstraction (`pd2hv/libs/pd/lop~.pd`, judge-read 2026-10-28): `@hv_arg $1 fc float 22050`;
control chain `loadbang → f $1 → hz2rad (fc · (6.28319 / samplerate~)) → clip 0 1 → t a a`; signal chain
`inlet~ → *~ (right = k) → pd @hv_obj __rpole~f (right = sig~ (k − 1)) → outlet~`. `__hv_rpole_f` HV_SIMD_NONE:
`*bOut = bIn0 − bIn1 · o->ym; o->ym = *bOut;` with `ym = 0.0f` at init → `y[n] = k·x[n] + (1−k)·y[n−1]`.
Lower as a hardcoded composite (like clip~/wrap~, NOT a general loader): k computed ONCE at init from the runtime
sample rate in hvcc's float order/precision, a new internal `Signal::RPole` node with ONE f32 state slot per lop~ node
(load → fmul/fsub → store, once per sample), the input memoised. Prove with constant-arg patches driven by
osc~/phasor~/sig~ (step response from 0 tests the init), two lop~ in series (two slots), no-arg lop~ (22050 → k
clipped to 1). Control inlet 1 (runtime cutoff) → honest hard error. K=1.

**Do NOT this cycle:** `noise~` (hvcc random seeding needs its own determinism study — later cycle), `hip~`/`bp~`/
`biquad~`/`rpole~` as user-facing objects, a general abstraction loader, control-rate objects (`loadbang`, `f`, `clip`,
`t`, `samplerate~`) as real objects, `expr` (D26), IR opt / fast-math / LLVM bump (D28), libpd (D27), edits to
`ci/run.sh`/`harness/*.sh` (propose, D14/D18).

---

*(Cycle-18 focus below — DONE + ACCEPTED: `wrap~` composite, hvcc test-wrap.pd verbatim clusters.)*

**Phase 3 breadth — cycle 18: `wrap~` (D42), completing hvcc's `test-wrap.pd`.**
Cycle 17 landed a standalone `phasor~ <f>` (ACCEPTED, judge-reproduced). hvcc's `wrap~` is an abstraction
(`pd2hv/libs/pd/wrap~.pd`, judge-read): objects 0=`inlet~`, 1=sub-canvas `pd @hv_obj __floor~f`, 2=`-~`, 3=`outlet~`;
connects `0→1`, `0→2:0`, `1→2:1`, `2→3` — so `wrap(x) = x − floor(x)`, with the SAME input fanned to both the
floor and the subtract's left inlet. `__floor~f` on HV_SIMD_NONE is `hv_floor_f = floorf` (HvMath.h `__hv_floor_f`).
In LLVM that is `llvm.floor.f32` (declared lazily like `llvm.fabs`/`maxnum`), then the existing two-signal `-~` arm.
Like `clip~` (D41), lower it as a hardcoded COMPOSITE expansion in `resolve_signal` — NOT a general loader — reusing the
`Signal::Sub` arm and a new elementary `Signal::Floor` (unary) node; the input node must be evaluated ONCE (memoised) so a
`phasor~` feeding `wrap~` advances once per sample. Prove hvcc's own `tests/pd/signal/test-wrap.pd` verbatim plus
negative-input and integer-boundary patches (native+wasm ≥90 dB) and a discrimination; test-osc.pd IR byte-identical. K=1.

**Do NOT this cycle:** a standalone `floor~` object surface beyond what `wrap~` needs (note: vanilla Pd has no `floor~`;
hvcc reaches `__floor~f` only via abstractions), a general abstraction loader, signal-rate `phasor~`, `expr` (D26),
IR opt / fast-math / LLVM bump (D28), libpd (D27), edits to `ci/run.sh`/`harness/*.sh` (propose, D14/D18).

---

*(Cycle-16 focus below — DONE + ACCEPTED; its bound-order wording `min(max(x,lo),hi)` is corrected by D41
to hvcc's real `max(min(x,hi),lo)`.)*

**Phase 3 breadth — cycle 16: lower the `clip~` abstraction as a composite `max~ $1 → min~ $2` expansion (D40).**
Cycle 15 completed the elementary SignalMath binop family by adding `max~` + `min~` as a new
comparison-min/max lowering kind (judge-reproduced: two-signal `osc~ a max~ osc~ b → dac~` and `min~`,
plus scalar `max~ 0`/`min~ 0`, all inf dB native+wasm; `%max = call float @llvm.maxnum.f32(float %s2,
float %s218)` matching hvcc's `fmaxf`, 0 fast-math; `test-osc.pd` IR byte-identical; 45/45 tests). With
both `max~` and `min~` proven, the natural next step in hvcc dependency order is the **`clip~`
abstraction** — the first composite whose only prerequisite is now met. hvcc's `clip~` is a Pd
sub-canvas abstraction (`clip~.pd`): its body clamps `x` to `[lo, hi]` via `max~ $1` (lower) then
`min~ $2` (upper), i.e. `clip(x,lo,hi) = min(max(x,lo),hi)`, defaults lower=0 upper=1. Cycle 16 (D40,
K=1) takes the SMALLEST honest first step on abstraction machinery: lower `clip~ <lo> <hi>` by
**EXPANDING it in the graph-walk to the already-proven `max~ <lo> → min~ <hi>` chain** (treat `clip~`
as a recognised COMPOSITE the pass rewrites into two existing binop arms with the creation args bound
to lower/upper), WITHOUT yet building a general sub-canvas/abstraction/`$N`/inlet-outlet loader. The
worker: (1) reads hvcc's actual `clip~.pd` (or its generated graph) and MATCHES the bound order +
defaults exactly (C1 — `max~` = lower first, `min~` = upper; verify, do not guess); (2) recognises
`clip~ <lo> <hi>` (carrying BOTH creation args — a minimal `pdparse.rs` change IS plausibly in scope
this time, unlike pure `#X obj` recognition; keep it minimal, STOP+propose if it grows) and expands it
to the `max~`/`min~` composite in the pass; (3) proves it against hvcc's `test-clip.pd`
(`sig~ 2 → clip~ -0.7 1.1`, a DC clamp to 1.1) AND an osc~-driven `clip~` patch whose signal actually
crosses both bounds, clustered against hvcc's render of the SAME patch (native+wasm, ≥90 dB);
(4) keeps ALL anchors green + byte-identical. If expanding `clip~` as a hardcoded composite turns out
to need the general sub-canvas loader even for this one object, STOP and report — the honest deliverable
is then the smallest piece of the loader that lowers `test-clip.pd` with the parity gate green.

**K decision for cycle 16 — K=1 (serial).** `clip~` is one dependent chain (recognise → expand to
`max~`/`min~` → wire → prove) touching `slice0.rs` (+ possibly a minimal `pdparse.rs` arg-carry). One
worker. K=1.

**Do NOT this cycle:** build a GENERAL abstraction/sub-canvas/`$N`/inlet-outlet loader (only the
`clip~`-specific composite expansion), add any object beyond `clip~` (no filters/table/delay/`line~`/
`adc~`), touch `expr`/`expr~`/`fexpr~` (Phase 5, D26), pursue IR optimization / fast-math / the LLVM-15
bump (Phase 4, D28), wire in vanilla-Pd/libpd (Phase 4, D27), or edit `ci/run.sh`/`harness/*.sh`
(propose, do not edit — D14/D18). A minimal `pdparse.rs` change to carry both creation args on the node
is plausibly in scope; keep it minimal and STOP+propose if it grows beyond that.

> **(Superseded) CYCLE-15 FOCUS (authored by the cycle-14 judge).** Add `max~` + `min~` (comparison-min/max,
> a NEW lowering kind) through the unified graph-walk pass via `llvm.maxnum.f32`/`llvm.minnum.f32` =
> hvcc's `fmaxf`/`fminf`. DONE + ACCEPTED (cycle 15): both land as dispatch arms reusing
> `resolve_binop_right`, no new kernel, 0 fast-math; two-signal `osc~ a max~ osc~ b` / `min~` and scalar
> `max~ 0`/`min~ 0` cluster with hvcc inf dB native+wasm (judge-reproduced: `%max = call float
> @llvm.maxnum.f32(float %s2, float %s218)`, two SSA operands; discrimination perturbed osc~ 441 → 0.92 dB
> sub-threshold); `test-osc.pd` IR byte-identical, all 8 prior anchors green, 45/45 tests. Completes the
> SignalMath binop family; unlocks `clip~`. Superseded by the cycle-16 `clip~` focus above.

> **(Superseded) CYCLE-13 FOCUS (authored by the cycle-12 judge).** Finish the elementary arithmetic
> family with `-~` (signal subtract, `fsub`) and `/~` (signal divide, `fdiv` with hvcc's
> divide-by-zero guard). DONE + ACCEPTED (cycle 13): both land as dispatch arms; two-signal
> `osc~ a - osc~ b` and `osc~ a / osc~ b` cluster with hvcc inf dB native+wasm (judge-reproduced; `/~`
> divide-by-zero matched via `fcmp oeq + select`; perturbed `/~` divisor → −0.03 dB); anchors
> byte-identical/green. Superseded by the cycle-14 `sig~` focus, which is superseded by the cycle-15
> `max~`/`min~` focus above.

> **(Superseded) CYCLE-14 FOCUS (authored by the cycle-13 judge).** Move off arithmetic to `sig~`
> (constant → signal, a `SignalVar`) — a non-binop constant SOURCE node. DONE + ACCEPTED (cycle 14):
> `sig~` lands as a `ConstantFP` source (no inlet, no phase, no kernel, 0 fast-math); `sig~ 0.25 →
> dac~` and `osc~ 440 * sig~ 0.5 → dac~` both cluster with hvcc inf dB native+wasm (judge-reproduced;
> no-arg default 0 matches hvcc; perturbed `sig~ 0.6` → 13.98 dB sub-threshold); all anchors
> byte-identical/green. Superseded by the cycle-15 `max~`/`min~` focus above.

> **(Superseded) CYCLE-12 FOCUS (authored by the cycle-11 judge).** Add `+~` (signal add)
> through the unified graph-walk pass reusing a plain `fadd`. DONE + ACCEPTED (cycle 12): `+~`
> lands as a single dispatch arm; two-signal `osc~ a + osc~ b → dac~` and scalar `+~ 0.5` both
> cluster with hvcc inf dB native+wasm (judge-reproduced; perturbed osc~ 111 → −0.00 dB);
> `test-osc.pd` + both `*~` patches byte-identical/green. Superseded by the cycle-13 `-~`/`/~`
> focus above.

> **(Superseded) CYCLE-11 FOCUS (authored by the cycle-10 judge).** Consolidate the two
> codegen builders into one graph-walking lowering pass over parsed nodes+edges, make the
> two-signal `*~` work, delete the redundant builder. DONE + ACCEPTED (cycle 11):
> `build_module_from_graph` lowers `osc~`/`*~`/`dac~` from one path; the second builder is
> deleted; two-signal `osc~ * osc~ → dac~` clusters with hvcc inf dB native+wasm
> (judge-reproduced); `test-osc.pd` byte-identical. Superseded by the cycle-12 `+~` breadth
> focus above.

> **(Superseded) CYCLE-10 FOCUS (authored by the cycle-9 judge).** Phase 3 BREADTH opened
> at the smallest honest increment: add the first new signal object `*~` (signal multiply),
> parser-driven on a real `osc~ → *~ → dac~` hvcc patch, clustered against hvcc. DONE +
> ACCEPTED (cycle 10): `*~` lowers reusing the existing `fmul` (0 fast-math), clusters inf
> dB native+wasm (judge-reproduced; perturbed scalar → 53.98 dB), `test-osc.pd` byte-identical.
> Superseded by the cycle-11 graph-walk consolidation focus above.

> **(Superseded) CYCLE-9 FOCUS (authored by the cycle-8 judge).** Phase 3 continues —
> HARDEN the parser's node-index correctness before any object breadth. DONE + ACCEPTED
> (cycle 9): the index rule now counts all node-creating records; a mixed-node test
> proves correct wiring under the index shift (and fails under the old rule);
> `test-osc.pd` IR byte-identical, native+wasm inf dB. Superseded by the cycle-10 breadth
> focus above.

> **(Superseded) CYCLE-6b FOCUS (re-authored by the cycle-6 judge).** Cycle 6 as originally
> authored (in-process IR `-O2` + per-kernel fast-math via inkwell) is **not
> implementable on pinned LLVM 11** (verified: no IR mid-end in the emit path — F1;
> no `LLVMSetFastMathFlags` before LLVM 15 — F3). The base defect is reconciled
> (`cycle6/integration` recreated at master HEAD `fc1b50e`, carrying the full cycle-5
> bench apparatus). **Cycle 6b's in-scope task (D24 option c):** raise ONLY the
> backend `OptimizationLevel` on the emit `TargetMachine` from `Default` to
> `Aggressive` — the one optimizer knob that works in-process through inkwell 0.4 /
> llvm-sys-110 — then (1) re-pass `ci/run.sh full` (parity native+wasm MUST still
> cluster ≥90 dB — backend codegen changes instruction selection, so this is a real
> test, not a formality), and (2) `ci/run.sh bench` to MEASURE whether it moves
> ns/sample. An honest "Aggressive moved nothing / broke parity → reverted" is a
> valid, expected-possible result (C6). **The IR-mid-end / fast-math fork (option a
> `opt -O2` shell-out vs option b LLVM≥15 bump) is escalated to the operator as
> APPROVALS A4** — the loop does not pick between them autonomously (a touches D8, b
> is a host-toolchain change). Still K=1 serial (one dependent kernel). **Do NOT**
> shell out to `opt`, bump LLVM, or add a global `-ffast-math` this cycle — those
> await A4.

**Collector note (R11 — now SATISFIED, keep enforcing):** the cycle-6 judge recreated
`cycle6/integration` at master's current HEAD `fc1b50e` (which carries BOTH cycle 5
AND the A2/A3 operator commits + PROJECT-BRIEF rule 11), so the base is correct by
construction. Every future cycle: integration base = master HEAD at fan-out time.
The deeper fix (D21: judge merges accepted integration→master on ACCEPT) is now
actually executed on master (log `2b43f7e`→`fc1b50e`), so "base on master HEAD" is
safe going forward.

**Carried nit (R10):** `docs/TOOLCHAIN.md`/the build-env hint should name the real
ARM gcc bin dir (`$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin`).
ARM run is descoped (D16) so not on the critical path — opportunistic doc fix.

## Open risks (judge maintains)

- **R1** Cross-target **link + run** is the blocker, not codegen (re-confirmed
  every cycle). **wasm is now RESOLVED (cycle 3):** a working user-space wasm
  toolchain is installed at `$HOME/.local/wasm-toolchain/` — **wasi-sdk-12
  (`wasm-ld` = LLD 11.0.0, clang 11.0.0)** + **wasmtime-cli 13.0.0**; the judge
  re-ran all three `--version` and linked+ran pdlang's own wasm object. *Note for
  reproducibility:* wasi-sdk 16/20 need glibc 2.27 (host is **2.26**), so
  **wasi-sdk-12 is the pinned working linker**; py-wasmtime must be 1.0.1 on
  py3.7 (the standalone `wasmtime` CLI is the robust runner). **ARM (cycle 4):
  RESOLVED at the D16 bar — emit+link proven, run descoped.** `arm-none-eabi-gcc`
  (xPack 10.3.1) + `ld` 2.36.1 + newlib are installed user-space at
  `$HOME/.local/arm-toolchain/xpack-arm-none-eabi-gcc-10.3.1-2.3/bin` (judge re-ran
  both `--version`); pdlang's thumbv7em object emits via its own TargetMachine and
  links. The ARM **run** needed `qemu-system-arm`/32-bit `qemu-arm`, which are
  absent from every Amazon Linux 2 repo (judge-confirmed) — and operator D16
  **descoped the ARM run**: native+wasm RUNs are the Phase-1 bar, so this is no
  longer a blocker. The live focus is now **Phase 2 perf measurement** (R9), not
  cross-target link+run.
- **R2** *(CLOSED, cycle 2)* Matching hvcc's `osc~` numerically. Resolved: hvcc's
  osc~ is an integer-phase phasor + 5th-order polynomial sine with true `fmaf`
  (NOT a wavetable — Plan's original premise was wrong); pdlang reproduces it
  bit-for-bit (inf dB). Documented in `docs/SLICE0-OSC-NOTES.md`, verified.
- **R3** *(CLOSED, cycle 2)* FP parity non-determinism on the slice. For this
  deterministic patch pdlang is bit-identical to hvcc; the oracle is proven to
  discriminate (60 dB on a 0.1% perturbation). Non-determinism re-opens only when
  a patch with RNG/`[random]` or a cross-target FP path enters (track per patch).
- **R4** *(RESOLVED — descoped, cycle 4)* Bare-metal/OWL integration-heavy. The
  thumbv7em object emits+links from pdlang's own TargetMachine (cycle 4), but no
  emulator here can RUN a freestanding Cortex-M image (`qemu-system-arm` absent
  from all repos; `qemu-user-static` has no 32-bit `qemu-arm` and runs Linux ELFs
  anyway). Operator D16 descoped ARM-run validation ("native and wasm is fine for
  now"). Re-open only if the operator re-prioritises OWL hardware; approval item
  A1 is resolved-by-descope.
- **R5** *(wasm CHECKED, cycle 3; re-applies to ARM)* Render-geometry contract.
  The candidate oracle asserts equal length before SNR; the **wasm** renderer
  matched 96000==96000 (judge-reproduced), and `wasm_candidate.sh` additionally
  asserts the requested geometry == the shim's compiled-in 48000/480/100 before
  emitting (exit 7 on mismatch — never a mislabelled buffer). The thumb/ARM
  re-check is **moot for now** (ARM run descoped, D16); the contract re-applies to
  any NEW runnable target or input-fed patch. The benchmark harness (R9) must also
  assert it renders the same 96000-sample geometry before timing, so a perf number
  is never taken on a mis-sized buffer.
- **R6** Input-less driver suffices for Slice 0/`osc~→dac~` — unchanged. Patches
  needing signal *inputs* still need an input-feeding driver (defer).
- **R7** *(CLOSED, cycle 4)* Durability. `git init` landed in place (owner
  `martin@rebeltech.org`, `.gitignore`, `harness/evidence/` tracked, 4 commits,
  clean tree — judge-verified). All artifacts now versioned. Convention: each
  cycle commits at exit as `martin@rebeltech.org`, local history only (no remote
  unless the operator names one).
- **R8** *(CLOSED, cycle 4)* Harness reproducibility. `ci/run.sh {quick|full}`
  now sets its own env including `PDLANG_WASM`; the judge ran `ci/run.sh full` in
  a **PDLANG_WASM-unset** shell → native inf dB + wasm inf dB, exit 0. The "every
  claim is a one-command re-run" discipline holds.
- **R9** *(cycle 5: harness BUILT, baseline MEASURED; Phase 2's central risk now
  partly retired)* The cycles/sample benchmark now EXISTS (`ci/run.sh bench`,
  self-contained, equal-geometry asserted, warmup discarded, N=200, median+spread),
  and the first HONEST native baseline is on record: pdlang ~1.00 ns/sample vs hvcc
  ~6.2, ratio ~0.16 on test-osc.pd (judge-reproduced). **This is a BASELINE, not a
  G4 claim.** The remaining risk is now about EARNING a defensible perf verdict from
  it: (a) a noisy/one-shot read — mitigated (median+spread over N≥10, enforced); (b)
  measuring unequal work — mitigated (R5 geometry guard aborts on mismatch); (c) an
  optimization silently breaking parity — the live guard for cycle 6: every
  fast-math/fusion kernel stays opt-in (C2) and MUST re-pass `ci/run.sh full` (G1)
  in the same cycle; (d) *(NEW, cycle 5)* **methodology asymmetry** — the baseline
  compares a DEBUG pdlang build to `-O2` hvcc, one patch, one host, and uses
  reference-TSC ticks (fixed-rate, not guaranteed retired core cycles) not PMU. A
  G4 verdict needs a like-for-like opt level (or a justified asymmetry) and ideally
  `perf`/PMU cycles — folded into cycle 6's task. *Cycle 6 DIAGNOSED (d) precisely:*
  the asymmetry is that pdlang's emit path runs **no IR mid-end at all** (R12/F1,
  judge-reproduced), so the baseline is a zero-IR-optimization pdlang object vs
  `-O2` hvcc. Closing it is now the named G4 task (D24), gated on A4. *Mitigation
  held:* cycles 5 and 6 made NO perf claim; the instrument is proven, interpretation
  deferred to a controlled like-for-like once the optimizer path is unblocked.
- **R10** *(low severity, cycle 4)* Doc/env nit: the documented build-env PATH
  (`$HOME/.local/arm-toolchain/bin`) does not contain `arm-none-eabi-gcc` (the real
  dir is `.../xpack-arm-none-eabi-gcc-10.3.1-2.3/bin`). Harmless while ARM is
  descoped; fix `docs/TOOLCHAIN.md`/the env hint when ARM is next touched.
- **R11** *(RESOLVED, cycle 6 — process/merge hygiene)* **Stale integration base.**
  Cycle 5's deliverable was initially unmerged to master, so the cycle-6 base forked
  at a stale snapshot (the collector/worker correctly reported BLOCKED). *Resolution:*
  by the cycle-6 judge wake the D21 reconciliation was executed on master
  (`2b43f7e` merge → `fc1b50e`), so master now == the accepted cycle-5 tip (carries
  bench + A2/A3 + rule 11, judge-verified). The judge recreated `cycle6/integration`
  at master HEAD `fc1b50e` and pruned the stale worktrees/branches. *Standing guard:*
  integration base = master HEAD at fan-out time, every cycle; the D21 accept-merge
  keeps that invariant true. Re-open only if a future cycle again forks off a
  non-master base.
- **R12** *(RETIRED as a blocker, cycle 7 — operator D28; technical facts preserved
  for Phase 4)* **Pinned LLVM 11 blocks both the IR mid-end pipeline and
  per-instruction fast-math, in-process.** Verified:
  (F1) the emit path runs the `TargetMachine` at `OptimizationLevel::Default` and
  writes the raw module — no `PassManager`, so no IR optimization; (F2) an in-process
  `PassManagerBuilder` or hand-assembled explicit-pass pipeline is a NO-OP through
  inkwell 0.4 / llvm-sys-110 (legacy-PM analysis deps DominatorTree/LoopInfo not
  scheduled via the `LLVMAdd*Pass` C-API on LLVM 11; standalone `opt` schedules them
  and works); (F3) `LLVMSetFastMathFlags` landed in LLVM 15 — `/usr/include/llvm-c/
  Core.h` on this host (LLVM 11.1.0) has 0 such entries, so lever (1) per-instruction
  fast-math via inkwell is impossible. *Impact:* the authored cycle-6 optimization
  task is not implementable as written. *Mitigation / path:* D24 — in-scope move is
  backend `Aggressive` only (c); the IR-mid-end fork (a `opt -O2` shell-out vs b LLVM
  ≥15 bump) is escalated to the operator as APPROVALS A4. This is the central open
  risk to G4 now (supersedes R1 as the live blocker).

- **R13** *(OPEN, cycle 19 — architecture, not a parity defect)* **Signal state lives in function-local
  allocas of the whole-render ABI.** `pdlang_render(out, sr, bs, nblk)` renders ALL blocks in one call; osc~/phasor~
  phases and (cycle 19) every lop~ `ym` slot are `alloca`s zero-initialised in the entry block, so state persists across
  blocks only WITHIN one call. The harness/oracle are unaffected (one call per render) and parity is real. But a real
  host (OWL, a DAW/wasm audio worklet) calls a process function PER BLOCK, which needs state in a persistent,
  host-owned context struct (`init(ctx, sr)` + `process(ctx, in, out, n)`), with the k-rate init constants (lop~ k/b,
  phasor~ inc) computed once in `init`. Every new stateful object (hip~ Del1, biquad~, delays) adds to the refactor.
  *Mitigation:* schedule a dedicated ABI cycle before the OWL RUN step of G2 and before tables/delays; keep the
  per-object state allocation centralised (one allocator in `build_module_from_graph`) so the move is mechanical.
  *Cycle 23:* the s~/r~ one-sample var is the sixth state kind. *Cycle 24 (D48)* schedules the additive ctx ABI.
  **MITIGATED cycle 24 (D49):** the additive ctx ABI (`render-emit-ctx`, `docs/STATE-ABI.md`) is judge-verified bit-identical to the render
  path on 47 anchors native+wasm; one allocator (`StateAlloc::alloc`) serves both. Every new stateful object MUST support both ABIs.
- **R14** *(CLOSED cycle 33, D66 — `ci/run.sh full` gates `sweep.py --corpus --quick --jobs 4` (89 rows, judge 157 s); the CI gate now covers every committed corpus row on native + wasm (emcc) + ARM link.)* *(cycle 32: the sweep is committed (`ci/run.sh sweep`, 73-row corpus, ~3.5 min at 4 jobs) but NOT in `full`; cycle 33 `w2-sweep2` gates its `--quick` form inside `full`.)* *(cycle 21 — verification coverage)* **The automated gate covers ONE patch.** `ci/run.sh full` clusters only
  test-osc.pd (+ unit tests). Every other object's parity (15 objects, 5 verbatim hvcc tests, the seed-pinned noise~ path) is proven by
  per-cycle manual judge/worker runs and by IR byte-identity of the anchors, not by the gate (G5). A regression in, say, lop~ arithmetic
  that also changed a unit-test-invisible path would only be caught by the next manual run. *Mitigation (proposal for the operator, not
  done autonomously because `ci/run.sh` is gate infrastructure):* add a `full` sub-tier that clusters the hvcc VERBATIM signal tests that
  pass (test-wrap, and test-noise/test-lop/test-hip under a fixed `--hvcc-seed`) plus a handful of committed TEST_*_PD anchors, native+wasm.
  Cost ≈ 10 × 2 × 4 hvcc builds per gate. Also note (shipping, not parity): a user compiling a noise~ patch WITHOUT hvcc must pass
  `--noise-seed` today; a documented pdlang-owned default seed policy is needed before noise~ is usable outside the oracle (G3).
  *Cycle 25:* still open; fan-in, ctx and ARM attributes are all verified only by manual judge sweeps (380 cmp + 7 harness patches).
- **R15** *(OPEN, cycle 22 — cross-target numerics)* *(cycle 42 judge: control unops/binops fold libm on the HOST glibc at compile time — 0 `%g`-visible differences on 27 vectors + w1 g1–g4 + judge j9; glibc `fmaxf(-0,+0)` = −0 vs wasi/emcc +0 → refused (B41). Signal `(int)(in*f2sc)` at |f| ≥ sr/2 is C UB: native vs emcc hvcc differ, ARM unknown (B40). ARM newlib `logf` still unmeasured.)* **Transcendentals computed at init use the TARGET's libm.** bp~'s `cos(ω)` is
  `llvm.cos.f32` at init: native lowers to glibc `cosf` (= the hvcc oracle's), wasm links wasi-libc `cosf`, which the cycle-22 worker
  measured 1 ULP off glibc on 20,112 of ~1.08e9 inputs in [0, 3.25) (judge did NOT reproduce; no render this cycle hit one). A 1-ULP a1
  delta would still SNR-cluster far above 90 dB in practice (a 10.01-vs-10 q change is 60 dB), so this is a bit-identity risk, not a
  parity failure — but it grows with every init-time transcendental (vcf~, mtof, osc~ from control) and bare-metal ARM needs a libm
  `cosf` at link time (emit-only today, D16). *Mitigation:* if a wasm render ever drops below inf dB on an init coefficient, either fold
  the coefficient at compile time in Rust (bit-checked vs glibc) when sr is known, or ship one pdlang-owned f32 cos for all targets.

- **R16** *(CLOSED cycle 26, D51 — was OPEN, cycle 23 — bit-identity vs hvcc's optimizer)* **hvcc fuses `[__mul~f] ~f> [__add~f]` into `__fma~f`; pdlang does not.**
  `HeavyGraph.fma_replacement` (hv2ir, HeavyGraph.py:457/693) rewrites a `*~` whose output feeds a `+~` into one `__hv_fma_f`, which under
  HV_SIMD_NONE is `hv_fma_f` = `fmaf` (true fused, one rounding) natively (`HvUtils.h:262`; emscripten would use `(a*b)+c`). pdlang emits
  `fmul` + `fadd` (two roundings). Judge-measured: plain `phasor~ 220 → *~ 0.3 → +~ ← noise~` = **151.20 dB**, noise feedback through
  hip~ (`r~ fb *~ 0.3 +~`) = **136.93 / 136.48 dB** native+wasm. Passes the oracle (> 90 dB) but is not bit-identical, and any anchor with
  `*~ → +~` already carried it silently (no prior anchor exercised it with a non-trivial input). *Mitigation:* a dedicated cycle that
  mirrors `fma_replacement`'s exact match conditions (read its source: fan-out, which inlet, constant vs signal operands) and emits
  `llvm.fma.f32` (explicit fma, not a fast-math flag — C2-clean); expect deliberate IR changes on matching anchors, gated on inf dB
  native+wasm; note wasm's `fma` lowering must be checked (wasm32 has no fused f32 op in MVP — LLVM calls libm `fmaf`).
  *Cycle 25:* exposure WIDENED by fan-in (a `*~` feeding a fan-in `__add~f` fuses in hvcc): judge `phasor~ 220 → *~ 0.3` + `osc~ 517` into
  dac~ L = **154.43 dB** native+wasm+ctx (worker: 150.60 dB). Scheduled as cycle 26 (D50).
  **CLOSED cycle 26 (D51):** `FmaPlan`/`Signal::Fma` mirror `fma_replacement` (render + ctx, `llvm.fma.f32`, 0 fast-math); judge's own 5
  probes: pdlang fma count == hvcc `__hv_fma_f` count, inf dB native+wasm+ctx; worker's (a)/(b)/(c) 151.20/136.93/136.48/154.43 → inf.
  `__fms~f` is two-rounding under HV_SIMD_NONE, so no rewrite. Residual wasm risk split out as **R20**.
- **R17** *(OPEN, cycle 24 — G2/OWL, pre-existing since the first `render-emit-arm`)* **thumbv7em objects are not executable on a
  Cortex-M4F.** Judge-checked (`llvm-objdump`/`llvm-readelf`, render AND ctx objects, and the committed `pdlang_render_arm.objdump.txt`):
  (1) soft-float calling convention despite the `eabihf` triple — `sr` arrives in `r2:r3` (`vmov d16, r2, r3`), no `Tag_ABI_VFP_args`, and
  `arm-none-eabi-gcc -mfloat-abi=hard` refuses the link ("uses VFP register arguments, c.o does not"); (2) `+vfp4` selects VFPv4-**D32
  with double precision**: init uses `vdiv.f64`/`vmul.f64`/`vcvt.s32.f64` and `d16–d18` (5 f64 ops, 9 d16+ refs per object), which
  FPv4-SP-D16 (Cortex-M4F) lacks → UsageFault on hardware. `pdlang_process`/the per-sample loop is f32-only (0 such ops). Never caught
  because ARM is emit+link only (D16) and the softfp link does not check FPU features. *Mitigation:* cycle 25 w2 (hard float ABI +
  `fpv4-sp-d16` features; deliberate ARM re-baseline).
  **CLOSED cycle 25 (D50):** root cause = the UN-normalized `thumbv7em-none-eabihf` string handed to the TargetMachine (`eabihf` parsed into
  the OS slot → soft float) + `+vfp4` (= D32 + FP64). Fix: `TargetMachine::normalize_triple` + `ARM_FEATURES = "+vfp4d16sp"`. Judge-checked on
  7 patches × render + ctx: `Tag_ABI_VFP_args: AAPCS VFP`, `FP_arch: VFPv4-D16`, `HardFP_use: Single-Precision`, 0 `.f64`, 0 d16+, sr in
  d0, hard-float link OK 14/14; the cycle-24 object is refused; the unit test fails with `+vfp4` restored. Soft-double init equivalence is
  by IEEE spec, NOT measured (no ARM execution, D16).
- **R18** *(OPEN, cycle 24 — G1 correctness, pre-existing)* **Signal-inlet fan-in is silently mis-lowered.** Pd (and hvcc's
  `cascade_expansion`) sum all signal connections into one inlet; pdlang's lowering resolves each inlet with `edges.iter().find(..)` and
  uses only the first edge (only `s~` rejects fan-in explicitly). Judge-measured vs hvcc (native, inf intra-cluster): two sources into dac~ L
  6.01 dB, into `*~ 0.5` 3.97 dB, into `lop~ 2000` 3.05/4.05 dB, into `hip~ 50` 0.17 dB; a fresh mixed patch 2.32 dB native+wasm (ctx and
  render paths identical — not a ctx defect). No committed anchor has fan-in, so the gate and the 47-anchor sweep could not see it. A
  silent wrong output is worse than a hard error (C6). *Mitigation:* cycle 25 w1 (implement hvcc's sum order; otherwise hard error).
  **CLOSED cycle 25 (D50):** `InletOrder`/`resolve_fanin` sum every signal inlet as a left fold in hvcc's effective order; judge's own
  patches (3-/4-edge mixed-magnitude, binop + `r~` re-appends, `*~` both inlets, lop~/hip~/bp~/clip~/wrap~, `s~` fan-in, noise~, identity
  `*~ 1`) inf dB native+wasm+ctx; cycle-24 binary −170.79 … 0.97 dB on them. Residual: R16 now applies to `*~` sources in a fan-in.
- **R19** *(OPEN, cycle 24 — infra)* **Harness/CI scratch dirs are keyed on `KIROCREW_SCRATCH`, not per process.** `harness.py` uses
  `$KIROCREW_SCRATCH/pdlang_harness` and `ci/run.sh` uses `$KIROCREW_SCRATCH/pdlang_ci_build` + a shared `CARGO_TARGET_DIR`; two concurrent
  runs in one scratch collide (judge cycle 24: overlapping runs returned "NO RESULT", never a false pass). Parallel workers share their
  parent's scratch. *Mitigation (no infra edit needed):* every parallel worker exports `KIROCREW_SCRATCH=$KIROCREW_SCRATCH/<worker-id>`
  before ANY build/harness/CI command (cycle-25 tasks carry this). A per-process harness dir is a later infra change (operator).

- **R20** *(CLOSED cycle 27, D52 — was OPEN, cycle 26 — G1 wasm bit-identity, pre-existing since Slice 0's wasm target)* **wasi-libc `fmaf` is not correctly
  rounded.** `llvm.fma.f32` on wasm32 (MVP, no fused op) lowers to a call into wasi-sdk-12's musl `fmaf`, which computes in double and
  relies on `fesetround` for its halfway correction (wasm has no rounding modes). Measured vs glibc `fmaf` (= the native hvcc oracle's): worker
  787,425 of 2,000,000 near-halfway triples differ by 1–2 ulp; judge (own generator, `j26/fmaf/fmat.c`, run under wasmtime v13) 7,811 of
  2,000,000 differ, max 1 ulp. Affects osc~ (since Slice 0) and every cycle-26 fusion on wasm. No measured render has been hurt (all inf dB),
  so it is a bit-identity risk, not a parity failure. *Mitigation:* cycle 27 w2-wasmfma (pdlang emits its own correctly-rounded fma for
  wasm32). Native lowers to FMA3 `vfmadd231ss` (host CPU target, lib.rs:177) — IEEE fused, = glibc; ARM to `vfma.f32` — IEEE fused.
  **Correction (cycle 27, w2, judge-accepted):** the worker's cycle-26 "787,425 / 2e6" was a generator artifact (unsequenced `rnd()` calls
  inside one expression → gcc and clang generated different triples); the real wasi rate is ~0.4 % of near-halfway triples. Root cause
  (w2, from the wasi-sdk-12 `libc.a` `fmaf.o` disassembly): musl's halfway fix-up needs `FE_TOWARDZERO`, absent on wasm32, so it bumps the
  result 1 ulp away from zero. **CLOSED cycle 27 (D52):** pdlang's wasm32 objects now call a private IR `@pdlang.fmaf.cr` instead of libc.
  Judge's own 10,010,648-triple sweep (deterministic generator, input hash identical native/wasm): 0 value mismatches vs glibc; stock 18,706.
- **R21** *(CLOSED cycle 30, D60 — judge: exp~ wasm render+ctx inf / 0 differing vs the emcc oracle on j1, j8; emcc-hvcc == container native-hvcc
  bit-for-bit on all 55 judge patches. The 54-sample gap of cycle 29 was the host glibc 2.26 only.)* *(cycle-29 update:)* On the new toolchain the question is reframed: judge j1 (exp~) wasi-sdk-34
  render == emcc-6.0.13 hvcc == container glibc-2.39 native hvcc (0/96000 differing); only the HOST glibc 2.26 native hvcc differs (54 samples,
  178.81 dB). w2's cycle-29 "emcc expf == wasi expf, 665/1e6 vs glibc" compared against glibc 2.26. Close after the cycle-30 full wasm re-proof.
  *(Original, cycle 27 — G1 wasm numerics; widens R15 to per-sample)* **wasi-sdk-12 `expf` is not correctly rounded**; glibc's is on the
  inputs hit (w1: 82/82). exp~ on wasm scores 170.47–180.46 dB (w1) / 176.37, 180.06 dB (judge) vs the native-hvcc oracle — PASS (> 90 dB), not
  bit-identical. NOT to be "fixed" by a pdlang CR `expf`: glibc `expf` is not guaranteed CR, so a CR expf would chase glibc rather than hvcc, and
  hvcc compiled for wasm would call the same wasi `expf` as pdlang. Resolution depends on the D52 operator question (which hvcc is the wasm oracle).
- **R22** *(CLOSED cycle 30, D60 — the helper is deleted; wasm fma is one libc `fmaf` call, wasi-sdk 34's is correctly rounded. Worker test-osc wasm
  16.1 → 11.6 ns/sample, not judge-timed.)* *(Original, OPEN, cycle 27 — G4 wasm perf)* **The wasm fma helper is a call per fma** (LLVM 11 here runs no IR inliner, R12): w2 measured
  test-osc under wasmtime 7.7 → 13.2 ns/sample (~1.7×; NOT reproduced by the judge). wasm CODE +93…+97 B per object. Phase 4 (inlining or a
  proven fast path); not a parity issue.
- **R23** *(CLOSED cycle 34 — every alloca hoisted to `entry`; judge scan 0/2695 outside `entry` over 856 `.ll` (base 61/274); bs-1 wasm renders of 20000 blocks run (base trap).)* *(was: OPEN — scheduled cycle 34 `w1-outfix` with R27 (one ref re-baseline, D67).)* *(cycle-32 update: w1-delay hit a wasm stack overflow at 48000/1/9000 blocks (worker, reproduced on base `19ab6bf`); delay testing at bs 1 needs long renders, so B3 is planned for cycle 34, after `w1-vd` releases `slice0.rs`.)* *(cycle 27 — G1/G2 robustness, pre-existing)* **`pdlang_render` has an `alloca` inside its per-block loop** (`b.body`), in the
  patch-less render AND the graph-walk render (judge IR scan: test-bp, k4_cos, patch-less); `pdlang_process` (ctx) allocates only in `entry`.
  Stack grows 16 B/block; w2 measured a wasm trap at 5000 blocks. CI (100 blocks) unaffected. Parked: BACKLOG B3 (D53).
- **R24** *(CLOSED cycle 30, D60 — wasm re-proven vs the emcc oracle: judge 110/110 inf, 0 differing; native 110/110; ARM 110/110 link.)*
  *(cycle 29:)* *(MITIGATED cycle 29 — judge re-proved native render+ctx 94/94 inf, ARM 94/94 link, fma == hvcc 47/47, 0 fast-math, hvcc intra inf under
  gcc 13.3; refs re-baselined once with the IR diff classified (w1 C1–C8). Wasm re-proof vs the emcc oracle = cycle 30, then CLOSE.)*
  *(Original, OPEN, cycle 28 — G1/G2/G5, toolchain migration, D55)* **Moving LLVM 11 → a recent LLVM changes every emitted byte.** Opaque pointers,
  new pass defaults and new backends (x86 / wasm / thumbv7em) can change instruction selection, FP contraction defaults or libcall choice, so
  "byte-identical vs the previous master" stops being available as an anchor check for one cycle. Mitigation: re-prove parity vs hvcc on every
  anchor (the oracle does not change on native), check 0 fast-math flags and fma count == hvcc again, and re-baseline refs once, deliberately.
  The hvcc oracle's own C compiler changes too (container gcc vs host gcc 7.3.1) — its intra-cluster SNR must stay inf.

- **R25** *(CLOSED cycle 32, D64 — fixed `delwrite~`/`delread~` lowered; verbatim `test-delwrite.pd` + judge's 5 fresh probes × 4 geometries 24/24 inf / 0 differing on native and wasm (emcc), ARM link; Option A ctx ABI; `vd~` continues as B14, cycle 33.)* *(cycle 31:)* *(OPEN, DE-RISKED cycle 31 — `harness/delay_model.py` reproduces hvcc sample-exactly (worker 13 rows, judge 9 rows incl. bs 37, 0 differing vs native AND emcc hvcc); the timers are a STATIC schedule (closed form == event model), so fixed delays need a ring buffer + init-time float32 sizing, no runtime scheduler. ABI: Option A chosen (D62). Implementation cycle 32 `w1-delay`; still open until the verbatim `test-delwrite.pd` clusters on all targets. Runtime delay messages / `vd~` stay out (B14).)* *(Original, cycle 30 judge — G1 breadth / ctx ABI)* **Delay lines need control-rate scheduling and an sr-sized buffer.** hvcc's generated C for
  the verbatim `test-delwrite.pd` (judge-read, `Heavy_heavy.cpp`): `hTable` resized at init from `sr · 58.6435 / 1000`, `sTabwrite`/`sTabread`
  heads on it, a `cTabhead`, and four `cDelay` timers (one at 58.6435 ms) that re-trigger the read and `mirror` the table — i.e. the signal
  output depends on control-message timing. pdlang folds control at compile time and its `pdlang_ctx_size()` takes no `sr`, so neither a
  runtime-sized table nor timers fit today. Mitigation: cycle 31 `w2-delay-model` models it first (no code), the judge then picks the
  smallest machinery (static schedule if the timers are periodic and data-independent) and the ABI change (additive only).

- **R26** *(OPEN — cycle 49 (D99): S6 abstractions + `$0` / `$N` LOWERED in the front end, several loadbangs in hvcc's priority order, `symbol <number>`, `$` labels (86 vectors); control tables scheduled cycle 50 (D100). Cycle 48 (D97): unknown-class strictness LOWERED (B50: every box pdlang does not lower is refused, connected or not); metro-fed `pipe` / `timer` lowered by a timing bound (B48; rest B55); escaped-space print labels = hvcc (B51; `$` labels rest, B56); S6 abstractions built on an unmerged branch, completion cycle 49 (D98). Cycle 47 (D95): misc control objects LOWERED (80 vectors + 5 expect rows); an UNCONNECTED unknown box is silently dropped (B50, scheduled cycle 48 with the metro-fed `pipe` proof B48 and escaped-space print labels B51, D96). Cycle 46 (D93): the RUN-TIME ctx queue LOWERED (`metro` / control `line` / self-rearming `del`, 74 vectors, long renders vs hvcc); cycle 47 (D94): misc control objects (`sel` / `poly` / `stripnote` / `makenote` / `random` / `tgl`) + expect-error vectors; metro-fed `pipe` refused (B48). Cycle 45 (D91): the STATIC timed class LOWERED (`del` / `pipe` / `timer` → `print`, init-time event table delivered by `pdlang_process`; 72 vectors); cycle 46 (D92): the run-time ctx queue for `metro` / control `line`. Cycle 44 (D89): `list` family + `pack` symbol slots + `until` LOWERED (69 vectors); timed output MODELLED line-exact (6/6 + probes, gated in `model`); cycle 45 (D90): the static timed class lowered (`del` / `pipe` / `timer` → `print`), the run-time queue (`metro`, control `line`) cycle 46. Cycle 43 (D87): value / routing / conversion objects LOWERED (60 vectors); cycle 44 (D88): `list` family + a model of timed output (del dispatch, `metro`, `pipe`, `timer`). Cycle 40 (D79): control fan-out order + control binops `+ - * /` (`w1-ctlbinop`). Cycle 39 (D78): `print` LOWERED as a host import; 4 verbatim `tests/pd/control` vectors line-exact native + wasm, gated (`ctlvec-pdlang`); judge j1/j2 MATCH. Cycle 39 (D77): FIRST runtime-control output — `w1-print` lowers `print` as a host import from the static schedule and gates the 4 simplest `tests/pd/control` vectors (native + wasm, line-exact vs golden + hvcc NONE). Cycle 38 (D76): oracle built — hvcc MATCH 98 of 108 calls; class S (loadbang-only, all prints at t 0) = 50 (75 with GUI as message objects); DESIGN-control-runtime: S needs no queue. Cycle 38 (D75): runtime control is next — `w2-ctlvec` builds the `tests/pd/control` vector oracle and designs `print` + runtime messages (model only). Cycle 36 (D72): `sig~` / `osc~` message targets added to the static schedule; the verbatim control tests are GATED rows (mono layout). Static subset LOWERED cycle 35 (D70): loadbang/msg/t/del → `line~` + `phasor~` inlets, verbatim test-line / test-phasor-signal / test-phasor-control bit-exact (judge, 2 new geometries) + judge q1–q4 × 4 geometries; remains open for runtime messages, `metro`, value objects, host input (B19) and for gating the verbatim rows (cycle 36). Previously: DE-RISKED cycle 33 — `harness/control_model.py` reproduces verbatim test-line / test-phasor-signal / test-phasor-control (worker 4 geometries; judge 3 geometries incl. 96000/64 + 2 fresh probes, 0 differing vs native AND emcc); loadbang-only {msg, t, del, line~, phasor~} graphs are a static sr-dependent event list (DESIGN-control §3). Lowering cycle 35 (D67).)* *(cycle 32 — G1 breadth)* **The remaining hvcc verbatim signal tests need a control/message layer.** Of the 16 `tests/pd/signal`
  files, 8 pass; the others use `loadbang`/`msg`/`t`/`del` driving `line~` (test-line, test-phasor-signal, test-phasor-control), `env~`→`print`
  (control OUT), `table`/`tabwrite~` (tables), or `vd~` on a bare `table` (test-vd). pdlang has no message path at all. Mitigation: cycle 33
  `w3-ctlmodel` models hvcc's control layer sample-exactly on two verbatim patches before any `Project/` work (the cycle-31 delay-model recipe), and
  decides whether loadbang-driven graphs compile to a static event schedule.

- **R27** *(CLOSED cycle 34 — `dac~` lowered as hvcc's `O = 0.0f; O = s + O`; judge j22 600 → 0 in the gated corpus, fresh k3/k5 × 4 geometries 0 differing (base 1473–27861); cost +14.5 % on test-osc → B22.)* *(OPEN, cycle 33 — G1 bit-exactness, pre-existing since Slice 0)* **Signed zero at `dac~`.** hvcc zeroes each output buffer and
  accumulates every signal into it (`__hv_zero_f(O0)` … `__hv_add_f(B, O0, O0)` in the generated `process()`), so an output sample is `y + 0.0f`
  and a `-0.0` becomes `+0.0`. pdlang stores `y` directly. Judge j22 (`judge-probes-cycle33`): 600 / 550 / 1200 samples (48k / 44.1k / 96k) of
  pdlang `-0.0` vs hvcc `+0.0` at inf dB — C1 passes, the "0 differing" claim does not. Only patches that can output an exact `-0.0` are affected
  (no earlier corpus row did). Fix: emit hvcc's accumulation (cycle 34 `w1-outfix`); it changes every render ref, so it shares one re-baseline with B3.

## Decisions log (append-only; judge maintains)

- D0 (setup): Rust + inkwell, direct LLVM IR, no MLIR for v1 — per KB verdict.
- D1 (setup): hvcc is the parity oracle; SNR-cluster, per-target, never bitwise.
- D2 (setup): vertical-slice-first; `osc~→dac~` is Slice 0.
- D3 (cycle 1, judge): LLVM major pinned to **11** (`inkwell llvm11-0`,
  `llvm-sys 110.0.4`, `LLVM_SYS_110_PREFIX=/usr`) — the only LLVM installable via
  yum here. Revisit only if a later-LLVM feature is needed and installable.
- D4 (cycle 1, judge): Slice 0 may **hand-construct** the `osc~→dac~` graph in
  Rust; the native Pd parser (G3's parser half) is deferred to Phase 3 breadth.
  Rationale: prove the IR→audio→parity path first (vertical slice) before the
  parser; both are required for G3 eventually, but the slice de-risks the harder
  (codegen/parity) half first.
- D5 (cycle 1, judge): Target sequence **native → wasm → OWL**, driven by linker
  availability (R1), not by target difficulty alone.
- D6 (cycle 2, judge): hvcc's `osc~` is confirmed a **phasor + 5th-order
  polynomial sine with true fmaf**, not a wavetable. pdlang reproduces it via
  `llvm.fma.f32`/`llvm.fabs.f32` intrinsics (true FMA, no contraction), giving
  bit-identical output. This is the canonical osc~ recipe for the parser later.
- D7 (cycle 2, judge): For a cross-target slice, **the parity claim requires a
  real RUN on that target**, not just an object emit. wasm "it links" ≠ done;
  Phase-1 wasm is not accepted until its render feeds the candidate oracle. (G2
  is "a real audio render on each target", per charter.)
- D8 (cycle 2, judge): pdlang must emit the wasm object via **its own inkwell
  `TargetMachine`** (the G3 path), not via clang `--target=wasm32`; clang is only
  acceptable for the non-DSP shim, exactly as the native shim is C/Rust glue.
- D9 (operator, 2026-10-27): **git commit owner is `martin@rebeltech.org`** (set
  repo-local, not global). Every pdlang commit is authored by that identity.
  Standing Task B1.
- D10 (operator, 2026-10-27): **Two-tier verification gate** (standing Task B2):
  `quick` = fmt/clippy + `cargo test` (every change); `full` = quick + SNR-cluster
  audio comparison vs the hvcc baseline, per target (before a cycle is accepted /
  an object is added). Engineer runs `quick` during work; judge runs `full` before
  ACCEPT and must not accept a cycle whose `full` tier is red.
- D11 (cycle 3, judge): **The pinned wasm toolchain for this host is wasi-sdk-12
  (`wasm-ld`=LLD 11) + wasmtime-cli 13.0.0**, installed under
  `$HOME/.local/wasm-toolchain/`. wasi-sdk 16/20 are rejected (host glibc 2.26 <
  required 2.27); py-wasmtime is pinned to 1.0.1 for py3.7. Treat the standalone
  `wasmtime` CLI as the canonical runner. Reusing LLVM major 11 for the wasm
  linker (same as D3) is a happy accident worth keeping.
- D12 (cycle 3, judge): **Cross-target harness launchers must be self-contained.**
  `wasm_candidate.sh` needs an unexported `PDLANG_WASM`, so the documented
  candidate command fails for a fresh shell (R8). Going forward every candidate
  launcher and the CI entry point (Task B2) sets its own env (toolchain paths +
  artifact paths), so any worker reproduces a parity gate with one command and no
  manual `export`. The ARM launcher must follow this from the start.
- D13 (operator, 2026-10-27): **The judge maintains a Language Compliance Matrix**
  (`docs/COMPLIANCE-MATRIX.md`) — per Pd object: parser status (G3) and audio
  verification status (G1), per target. It is a STANDING judge duty, refreshed
  once per judge cycle from VERIFIED evidence only (C6), and survives the judge's
  per-cycle rewrite of `TASKS.md` because it is governed here. Object surface =
  hvcc `core/hv2ir/HLang*.py` + `generators/ir2c/`. Seeded mid-cycle-4 by operator
  request; first judge-owned refresh due the next judge wake. It is the concrete,
  per-object scoreboard for G1+G3 breadth and for catching silent drift.
- D14 (operator, 2026-10-27): **Parallel fan-out loop + C3 relaxed to git
  worktrees.** user authorized the judge to fan out several INDEPENDENT workers
  per cycle, each in its own `git worktree` (not a `cp` clone). Protocol: the judge
  authors `progress/FANOUT.json` (K workers, each a DISJOINT `owns_files` set + a
  `cycleN/<id>` branch + a worktree under `../pdlang-worktrees/`); `loop_dispatch.py`
  is a state machine over `STATE.json.stage` ∈ {awaiting_judge, fanout,
  awaiting_collect}; a COLLECTOR merges the branches to `cycleN/integration`, runs
  the full gate on the merged tree, and writes the single PROGRESS entry; a fresh
  judge then reviews. Invariants: (a) only the judge + collector write shared files
  (PLAN/PROGRESS/STATE/TASKS/CHARTER/MATRIX/FANOUT); a worker writes only its
  worktree + `progress/fragments/<id>.md` + its own FANOUT status. (b) K=1 serial
  is the default; parallelism requires the judge to CERTIFY disjoint ownership.
  (c) worktrees pruned after ACCEPT. (d) the judge reviewing cycle N is a fresh
  wake, never one of N's workers — independence preserved. Charter C3 reworded
  accordingly (the one charter change, by operator escalation per the Charter's
  own amendment rule).
- D15 (operator, 2026-10-27): **The judge bubbles operator-action blockers up to
  user via an approval queue.** `progress/APPROVALS.md` is an append-only queue
  (shared file — judge-only writes, per D14) of blockers that ONLY the human
  operator can clear (an install the agent can't do, a host-env change, physical
  hardware, a policy/security decision). STANDING judge duty, every cycle: (1) open
  a new item for any such blocker this cycle, with needs / why-the-agent-can't /
  blocks / smallest-next-step — never silently absorb an operator-action blocker as
  merely "honest-blocked"; (2) if any item is open, actively `send_message` user
  (dashboard notification) naming the open ids, so it reaches the bell and does not
  sit unseen in a file; (3) mark items `resolved` (date + how) once cleared and
  verified, never delete. Distinct from an ordinary engineering blocker the loop
  can work through itself — only true operator actions go here. Seeded mid-cycle-4
  by operator request with A1 (no `qemu-system-arm`), A2 (rustup/clippy absent),
  A3 (security gate over-matches multi-line toolchain-download probes).
- D16 (operator, 2026-10-27): **ARM-RUN validation descoped — native + wasm is the
  bar for now.** user: "Going forward, skip QEMU validation: native and wasm is
  fine for now." Effect: Phase 1 "all three targets on the slice" is **COMPLETE
  when native RUNs + wasm RUNs parity-clean AND ARM (thumbv7em) EMITS + LINKS**
  (all verified cycle 4) — the ARM *execution*/SNR step (old tasks 4.1-run/4.2-run/
  4.3, approval item A1) is dropped and A1 is resolved-by-descope. Goals unchanged:
  G2 "three targets from one IR" still holds (ARM is a real emitted+linked
  thumbv7em object from pdlang's own TargetMachine); only the ARM *run*-based G1
  parity check is deferred. The judge must NOT gate Phase-1 acceptance on an ARM
  run, must NOT spend cycles chasing qemu/OWL, and may advance to Phase 2 (fusion +
  vectorized math, measured perf vs hvcc) once native+wasm are solid. Re-open ARM
  run only if the operator re-prioritises OWL hardware.
- D17 (cycle 4, judge): **Phase 1 is COMPLETE at the D16 bar; Phase 2 opens with
  measurement, not optimization.** All three targets are proven to their required
  level — native + wasm RUN bit-identical to hvcc (inf dB, judge-reproduced), ARM
  thumbv7em EMITS+LINKS from the same `build_slice0_module` via pdlang's own
  inkwell TargetMachine (D8), ARM run descoped (D16). G2 "three targets from one
  IR" holds. The next cycle (5) does NOT optimize: it BUILDS the cycles/sample
  benchmark (pdlang `pdlang_render` vs hvcc render, native, N runs, median+spread,
  same 96000-sample geometry asserted) and records the first HONEST baseline. Perf
  claims (G4) and fast-math/fusion kernels (C2, parity-gated) come in cycle 6+,
  each re-passing `ci/run.sh full` in the same cycle it lands. Rationale: the same
  "prove the measurement path before the payload" discipline that de-risked wasm
  and ARM — you cannot claim "≥ hvcc" without a reproducible way to measure it, and
  there is no benchmark harness in the tree today.
- D18 (cycle 5, judge): **The benchmark instrument is accepted; the baseline is a
  baseline, not a verdict; and a toolchain-surfaced style/lint gate is fixed at the
  gate, not weakened.** Three sub-decisions from the cycle-5 ruling:
  (a) `ci/run.sh bench` is the canonical cycles/sample instrument — self-contained,
  equal-geometry asserted (R5), warmup discarded, N≥10 median+spread, labels the TSC
  proxy honestly. The cycle-5 native baseline (pdlang ~0.16× hvcc on test-osc.pd) is
  **recorded as a measurement of the two artifacts as the parity gate builds them**,
  NOT a G4 claim; a perf verdict is earned only under a controlled like-for-like
  methodology (comparable opt level, ideally PMU retired cycles) with parity held.
  (b) When restoring a toolchain (A2/A3) surfaces PRE-EXISTING repo-wide style/lint
  debt, the **judge fixes it at the gate** (cargo fmt + minimal, documented clippy
  `#[allow]`) as a one-time shared-file change (D14 scope), re-proving parity after —
  rather than making the gate advisory (weakens G5) or deferring it to an approval
  item. The two-tier gate (D10) stays HARD. (c) A clippy `approx_constant` on a
  constant that INTENTIONALLY mirrors hvcc's literal (parity-oracle provenance) is
  suppressed with a commented `#[allow]`, NOT rewritten to `std::f64::consts::TAU`
  (even though bit-identical), to keep the "this matches hvcc bit-for-bit" intent
  explicit in the source.
- D19 (operator, 2026-10-27): **Benchmark regression is TRACKED, not BLOCKED.** The
  judge keeps an append-only cross-revision benchmark record at
  `progress/BENCH-HISTORY.md` — one row per accepted revision (cycle + SHA) per
  benchmarked patch, with `Δ vs prev` and a `Regression?` flag. A revision that is
  measurably slower than the previous one for the same patch is **still accepted** if
  it holds parity (G1) and meets its DoD; the slowdown is recorded and flagged with a
  one-line cause, NEVER used to fail the cycle. The hard gate stays parity + DoD only
  (C4/D10); perf is a tracked signal, not an enforced gate, until the Phase-4 G4
  verdict. Rationale (operator): regressions must be *visible across revisions* so a
  later cycle or the human can decide whether to pay one back — but an auto-block on
  perf would fight the opt-in/parity-first discipline (a parity-preserving revert is
  the right call even when it is slower). The judge maintains this every cycle that
  changes emitted code; docs/infra-only cycles carry prior numbers forward.
- D20 (operator, 2026-10-27): **Each milestone gets a RELEASE with a pinned benchmark
  + compliance record.** The judge records milestone releases at
  `progress/RELEASES.md` — cut at a **phase boundary or a human-named milestone**
  (NOT every cycle). Each release pins: the revision (SHA + cycle, local annotated
  tag `pdlang-m<N>`, `martin@rebeltech.org`, NO push — D9), a **benchmark snapshot**
  (the BENCH-HISTORY rows as of that SHA), and a **compliance record** (the rollup
  table copied from COMPLIANCE-MATRIX.md as of that SHA). A release is a durable
  comparable RECORD ("at milestone M: covered X objects, ran at Y ns/sample"), not a
  deploy — nothing is published. The judge cuts **M1 (Phase 1: three targets on the
  osc~ slice)** retroactively from the cycle-4/5 state on its next wake, then M2 at
  Phase-2 completion, from evidence it reproduced itself (C6).
- D21 (operator, 2026-10-27): **The judge MERGES the accepted integration branch to
  `master` on ACCEPT — the loop's missing invariant.** Root cause of the cycle-6
  block: the loop had NO step that ever advanced `master` through accepted work. The
  collector was told "do NOT merge to master" and the judge's accept only revised
  docs + authored the next fanout, so `master` moved only via direct operator commits
  (cycle-4 era + the A2/A3 commits). Cycle 5's entire deliverable lived solely on
  `cycle5/integration`, never merged down. R11 then correctly said "base cycle 6 on
  master HEAD" (to carry A2/A3 forward) — but master lacked cycle 5, so cycle 6 forked
  off a base missing its own foundation, which `w1-opt` hit and honestly reported as
  BLOCKED. **Fix:** on an ACCEPT verdict (and only then), the judge does
  `git checkout master && git merge --no-ff cycleN/integration`, so master is always
  the accepted tip and "base next cycle on master" (the FANOUT `base_branch` default)
  becomes TRUE by construction. If master diverged (operator commits during the
  cycle), the judge reconciles FIRST — merge master's unique commits into integration
  (or rebase), re-run `ci/run.sh full` to confirm parity holds, then merge to master;
  if reconciliation conflicts non-trivially or breaks parity, leave master untouched
  and record a blocker (C5). PARTIAL/REJECT never merges. Local-only, no force-push,
  no push (D9/C5). Worktree pruning moves to this same ACCEPT step. Wired into
  `loop_dispatch.py` (JUDGE PART 1 merge step + COLLECT no-merge note). **Cycle 6 is
  the first cycle this applies to:** its judge wake must reconcile cycle5/integration
  (which carries cycle 5 + the D19/D20/D21 governance commit `3ed5a60`) with master's
  A2/A3 commits, land the result on master, and re-base cycle 6 on that — before the
  optimization task can run.
- D22 (operator, 2026-10-27): **Explicit branch/worktree ownership per role.** To
  remove ambiguity about who may touch what: the **JUDGE** owns the `master` branch
  and the **central worktree** (repo root) — the only role that checks out, commits,
  or merges on master (this is where verify + merge-on-ACCEPT, D21, happen). Each
  **ENGINEER worker** owns ONLY its own branch `cycleN/<id>` and its own worktree
  under `../pdlang-worktrees/` — never master, integration, the central worktree, or
  another worker's refs. The **COLLECTOR** owns the **integration branch**
  `cycleN/integration` — it merges worker branches into integration (in the central
  worktree, lent by the judge) but never advances master. Codified in Charter C3,
  the dispatcher docstring, and all three role prompts in `loop_dispatch.py`. A role
  operating outside its owned refs is a C3 violation to report, not a shortcut.
- D23 (operator, 2026-10-27; **SUPERSEDED by D31**): **Roles self-trigger the next wake (less waiting).**
  Previously each role STOPPED and the next role waited for the next hourly cron
  tick (~1h idle per hand-off). Now each role, as its FINAL step after stopping its
  own work, fires the loop cron once (`cron_trigger` job `773ba43e`) so the next
  role starts IMMEDIATELY in a FRESH independent session: **judge -> engineer**
  (after authoring the fanout), **sole engineer -> collect** (after flipping its
  status; a multi-worker fanout triggers collect when the parallel batch completes),
  **collect -> judge** (after setting awaiting_judge). A trigger starts a clean wake
  exactly like a scheduled tick, so the independence guarantee (judge never sees the
  engineer's chain of thought) is PRESERVED — a role must NEVER continue into the
  next role inside its own session. The hourly schedule stays as a safety net if a
  trigger is missed or fails. Wired in the cron message + all three role prompts.
  NB: the cron runs `persistent_session=false` (fresh key per wake), which is
  required for independence. The trigger is issued via the SHELL CLI
  `kirocrew cron trigger 773ba43e`, NOT a cron MCP tool: a headless cron wake may
  not have the kirocrew-cron MCP tools loaded (observed on the first judge wake,
  whose self-trigger did not fire and fell back to the hourly net), whereas the
  `kirocrew` CLI is always on PATH. Triggering only FIRES the job and does not need
  the owning session key (unlike pause/resume/remove), so a fresh-key wake can do it.
- D24 (cycle 6, judge): **The optimizer path for G4 is gated on a pinned-LLVM-11
  limitation; the in-scope move is backend `Aggressive`, the IR-mid-end fork is
  escalated.** Cycle 6 established (judge-reproduced) that pdlang's emit path runs
  **no IR mid-end** (`emit_object_for_triple`/`emit_native_object` build the
  `TargetMachine` at `OptimizationLevel::Default` and `write_to_file` the raw module;
  no `PassManager`/`populate*` — F1), so the cycle-5 baseline's debug-vs-`-O2`
  asymmetry (R9(d)) is concretely the **missing IR optimization pipeline**, not a code
  defect. Closing it has three options: **(a)** shell the IR stage to `/usr/bin/opt
  -O2` before codegen (opt IS present, LLVM 11) — but an external tool in the compile
  path is in tension with **D8**; **(b)** bump the pinned LLVM (D3) to ≥15 (gets the
  IR-pass C-API *and* `LLVMSetFastMathFlags`, absent before 15 — F3) — a host-toolchain
  change; **(c)** raise only the backend `OptimizationLevel` to `Aggressive` — the one
  knob reachable in-process via inkwell 0.4 / llvm-sys-110, which does NOT touch the IR
  mid-end. **Ruling:** (a) and (b) are operator decisions (D8 interpretation / toolchain
  bump) — escalated together as **APPROVALS A4**, the loop does not pick between them
  autonomously. (c) is cycle 6b's in-scope task: attempt it, re-pass `ci/run.sh full`
  (parity MUST hold — backend codegen is the real test), measure with `ci/run.sh bench`;
  an honest null/revert is a valid result. The in-process `PassManagerBuilder`/
  explicit-pass route is a NO-OP on this toolchain (F2: legacy-PM analysis deps not
  scheduled through the `LLVMAdd*Pass` C-API on LLVM 11) and must not be reported as an
  optimization. **No global `-ffast-math`, no `opt` shell-out, no LLVM bump until A4 is
  resolved.**
- D25 (cycle 6b, judge): **The in-process optimizer is EXHAUSTED; G4 is now hard-gated
  on A4; cycle 7 does the A4-independent methodology half, not perf.** Cycle 6b
  executed D24 option (c) — backend `OptimizationLevel::Default`→`Aggressive` on the
  native emit path only (judge-verified: single-site in `emit_native_object`, probe +
  wasm/ARM paths stay `Default`). Parity HELD (native+wasm inf dB re-run on the merged
  tree, C2 guard 4/4) and the knob is genuinely live (emitted object 2016→2032 B, md5
  differs), but the ns/sample delta (~0.005) is **inside the 0.11–0.17 intra-run
  spread → noise, not a speedup** (judge-reproduced bench: pdlang 0.9916, hvcc 6.1782,
  ratio 0.1605). Accepted and merged to master `0ffa1ed` (D21 reconciled master's
  disjoint loop-infra commit `8e4e538` cleanly; full gate re-verified on the
  reconciled tree before commit). **Consequence:** `Aggressive` was the LAST optimizer
  knob reachable in-process on pinned LLVM 11, and it does not move this kernel — so a
  real G4 verdict now REQUIRES the IR mid-end, which is blocked on **APPROVALS A4**
  (option a `opt -O2` shell-out vs option b LLVM≥15 bump). There is no remaining
  autonomous optimizer move on this slice. **Cycle 7 (K=1):** rather than idle, do the
  ONE A4-independent half of the R9(d) methodology cleanup — align the bench's pdlang
  build/opt level to hvcc's `-O2` (or document precisely why the debug-vs-O2 label
  concerns only the shim/driver, since the DSP kernel is pdlang IR not rustc-compiled
  code), parity-gated and re-measured — so the moment A4 clears, the measurement is
  already like-for-like and only the named IR-mid-end asymmetry remains. If user
  resolves A4 before the cycle-7 fanout wake, re-author cycle 7 to the chosen
  IR-mid-end path instead. No new objects / no parser (Phase 3, D4); no A4-gated move.
- D26 (operator, 2026-10-27): **The `expr` family gets its own Phase 5; build a
  native parser + IR emitter, do NOT integrate hvcc's expr compiler; first step is a
  research spike.** Three parts, per user:
  (1) **Scope move.** `expr`/`expr~`/`fexpr~` is pulled OUT of Phase 3's object-breadth
  sweep and given a dedicated **Phase 5** (after Phase 4 harden). Rationale: expr is an
  embedded expression *language* with its own grammar, ~40 functions, typed slots
  (`$f/$i/$v/$s`) and a per-sample feedback recurrence for `fexpr~` — a compiler inside
  the compiler, not an object to port, so it does not belong in the breadth pass.
  (2) **Approach change — reverses the earlier "prebuilt bitcode first" note.** Phase 5
  is about building pdlang's OWN expr parser and LLVM-IR emitter. Do **NOT** integrate,
  wrap, or shell out to hvcc's expr→C compiler as a bitcode stopgap. The deliverable is
  a native Rust front end (grammar → AST → inkwell IR, scalar for `expr`/control, vector
  per-sample for `expr~`, serial-recurrence for `fexpr~`), parity-gated by the SNR
  oracle against hvcc's `tests/test_signal_expr.py` / `test_control_expr.py` vectors —
  same proven recipe as the osc~ slice, one layer down. This supersedes the
  COMPLIANCE-MATRIX note that said "keep as prebuilt bitcode initially"; the matrix
  should be updated to reflect the native-from-the-start Phase-5 plan.
  (3) **First step = RESEARCH SPIKE (before any build).** Phase 5 opens with a survey of
  existing Rust and LLVM expression engines/parsers (e.g. Rust crates: `pest`, `lalrpop`,
  `chumsky`, `nom`, `rhai`/`evalexpr`-style expression evaluators; LLVM-side: any
  reusable expression-to-IR lowering, the Kaleidoscope pattern, MLIR affine/arith if ever
  revisited) — evaluate fit, licensing, maintenance, and whether to reuse vs hand-write,
  written up as a Phase-5 research note before committing to an implementation. The osc~
  AST→IR recipe is the fallback baseline if nothing off-the-shelf fits.
  Phase 3's object list no longer lists expr; its patch-grammar parser (G3) is unaffected
  and still lands in Phase 3.
- D28 (operator, 2026-10-27): **Drop the like-for-like opt requirement; accept
  hvcc-`-O2`-vs-pdlang-unoptimised; defer the LLVM-15 bump to Phase-4 hardening.**
  Resolves the open A4 decision. Operator: *"I'm not interested in precise
  like-for-like comparison, having hvcc -O2 against pdlang unoptimised is fine"* and
  *"consider bumping to llvm 15 in a hardening / refinement phase, not now."*
  Consequences: (1) the R9(d) debug-vs-`-O2` asymmetry is **accepted and documented,
  not a blocker** — perf numbers are reported with the asymmetry stated plainly (C6),
  and **G4 is no longer gated on an IR mid-end**. (2) R12 ("real G4 gate = IR mid-end,
  A4-blocked") is **retired** as a blocker: there is no A4 gate anymore; perf work
  proceeds on the current toolchain. (3) The **LLVM 11 -> ≥15 bump** (A4 option b —
  gets the IR-pass C-API + `LLVMSetFastMathFlags`, which also unblocks the original
  per-kernel fast-math lever) moves to **Phase 4 (harden/refine)** as a planned
  refinement, NOT pursued in Phase 2. (4) `opt -O2` shell-out (A4 option a) is not
  needed and may stay declined under D8. APPROVALS A4 -> resolved; queue empty. Net:
  the loop is unblocked — Phase 2 can wind down (perf characterized, not maximized) and
  the project can move toward Phase 3 breadth + the patch parser, with real
  optimization revisited in Phase 4 after the LLVM bump.
- D27 (operator, 2026-10-27): **Validate & benchmark against VANILLA PURE DATA, not
  just hvcc (Phase 4).** hvcc is a reference *compiler* with its own numeric quirks;
  vanilla Pd (Miller Puckette's `pd`) is the ground-truth reference implementation,
  and hvcc↔Pd are not guaranteed to agree. Phase 4 (harden) adds vanilla Pd as a THIRD
  reference renderer, preferably via **libpd** — whose per-block entry point
  `libpd_process_float()` is the direct analog of hvcc's `hv_processInline()` (Bela
  integration notes), so it plugs into the EXISTING SNR-cluster oracle + bench harness
  as a sibling of `render_driver.c`, reusing the geometry assertion, warmup/median/
  spread, and `ci/run.sh` tiers. Deliverables: a ground-truth `snr(pd, pdlang)`
  validation (the real G1 fidelity number — expected below the hvcc↔pdlang `inf dB`,
  since Pd and hvcc are different engines; that gap is the point), an informative
  `snr(pd, hvcc)`, and a `pd`-vs-`pdlang` cycles/sample column in BENCH-HISTORY (the
  comparison a Pd user actually cares about, G4). `pd -nogui -nrt` + `writesf~` is the
  cross-check fallback. BSD-3; deterministic-by-SNR-cluster (Pd is not bitwise-stable
  either); **Phase-4 scope only**, not a Phase-1/2 gate. Full method + caveats:
  `docs/RESEARCH-vanilla-pd-validation.md`. (Charter Definition of Success already
  names the OwlProgram corpus + SNR oracle; this makes vanilla Pd an explicit reference
  alongside hvcc — no goal change, G1/G4 unchanged.)
- D29 (cycle 7, judge): **Phase 2 is CHARACTERIZED and winds down; Phase 3 opens with
  the native Pd patch parser on the proven osc~ slice.** With A4 resolved (D28 — perf
  asymmetry accepted, real IR optimization + LLVM-15 bump deferred to Phase 4) the
  APPROVALS queue is empty and there is no autonomous perf work left on this toolchain
  in Phase 2. Rather than idle, the loop advances to Phase 3 at the smallest honest
  vertical-slice-first increment (D4/brief §8): cycle 8 builds the first slice of
  pdlang's OWN Pd patch parser (G3's parser half, long deferred) by parsing the
  Slice-0 `test-osc.pd` file and feeding the EXISTING `build_slice0_module`, so the
  osc~→dac~ pipeline runs file→parsed-graph→IR→audio. The parity gate (`ci/run.sh
  full`, native+wasm inf dB) is the hard known-good oracle — the hand-built graph
  already clusters with hvcc, so a correct parser keeps the gate green and cannot hide
  a defect. Scope-bounded: only the objects/connections `test-osc.pd` contains; NO
  object breadth beyond it, NO expr (Phase 5, D26), NO IR optimization / fast-math /
  LLVM bump (Phase 4, D28), NO libpd (Phase 4, D27). K=1 serial (single dependent
  chain). Rationale: the same "prove the path on a known-good artifact first"
  discipline that de-risked wasm, ARM, and the bench — parse a patch whose correct
  output is already pinned before parsing anything whose output is unknown.
- D30 (cycle 8, judge): **Phase 3 is OPEN — the native Pd patch parser exists and
  drives codegen; cycle 9 hardens its node-index correctness before any object
  breadth.** Cycle 8 landed `Project/src/pdparse.rs` (a focused record parser for
  `#N canvas`/`#X obj`/`#X connect`) and wired `build_slice0_module` to parse
  `test-osc.pd` and derive the two oscillator frequencies + L/R routing FROM THE
  PARSE (literals gone), proven byte-identical to the hand-built IR with
  native+wasm inf dB (judge-reproduced). Two cycle-8 process notes recorded, not
  swept: (i) the worker claimed `ci/run.sh full => EXIT 0` but it did not reproduce
  (the merged-tree gate aborted at `cargo fmt --check` on two rustfmt violations in
  the worker's own `pdparse.rs`); the judge applied a one-time whitespace-only fmt
  fixup (D18) and re-verified parity, and flagged the false claim as a worker C6
  lapse. (ii) the worker never wrote its required fragment
  `progress/fragments/w1-parser.md` — the coverage content lived in the evidence
  file instead. **Cycle-9 ruling:** the parser's node-index rule is INCOMPLETE (it
  counts only `#X obj`, but Pd advances the node ordinal on every node-creating
  record), a latent mis-wire on any mixed-node breadth patch. Cycle 9 (K=1) fixes
  the index rule to count ALL node-creating records (an unrecognized class becomes a
  tracked placeholder node, never skipped), adds a mixed-node unit test proving
  connections resolve correctly, and keeps `test-osc.pd` parity green with the
  emitted IR byte-identical (no new object, no Phase-4/Phase-5 move). Rationale:
  remove the known correctness landmine on the proven patch BEFORE the first breadth
  cycle can hide a defect inside it — vertical-slice-first, one patch stays the oracle.
- D31 (operator, 2026-10-27): **No self-trigger; a fixed 10-minute schedule drives
  every hand-off (supersedes D23).** D23's self-trigger (each role firing
  `kirocrew cron trigger 773ba43e` as its last step) proved unreliable in practice —
  wakes repeatedly fell back to the scheduled tick because a role either ran under a
  pre-fix prompt or did not execute the final shell step, so the "less waiting" goal
  was not actually met and the cadence was unpredictable. Operator decision: REMOVE
  the self-trigger entirely. Every role now does its work, sets STATE.json to the
  next stage, and STOPS — it never fires the cron and never continues into the next
  role. The loop cron interval is set to **every 10 minutes** (was 23m), so each
  hand-off advances on the next tick (≤10 min idle, bounded and predictable). The
  independence guarantee is unchanged and in fact simpler: every role is a fresh
  scheduled wake, no role continues in its own session. The dispatcher still has no
  lock of its own; overlap is impossible because the cron session serializes one turn
  at a time and a due tick that lands on a running wake is deferred, and the
  dispatcher is idempotent (a redundant wake with no actionable stage resolves to
  `idle` and does nothing). Wired: cron message + all three role prompts + dispatcher
  docstring cadence note. NB D23's CLI-vs-MCP trigger analysis is now moot.
- D32 (operator, 2026-10-27): **Operator/session changes go on a dedicated `session`
  branch in a `session` worktree; the judge integrates it, no one commits on master
  directly anymore.** Supersedes the earlier operator rule of committing
  session-directed changes straight onto master. New flow: (1) when the operator
  directs changes in a session, they are committed on the **`session`** branch in the
  session worktree (/work/crew/workspace/pdlang-worktrees/session), NOT on master. (2) The judge, as its
  **PART 0** (first action every wake, before verify/author), merges `session` ->
  master, so operator changes land before anything else (ff-only when possible, else
  a no-ff merge; a conflict is recorded as a blocker and master left untouched). (3)
  After the judge merges the accepted worker/integration work to master in PART 1
  (the D21 ACCEPT merge), it **rebases `session` onto the new master** so the next
  operator commit sits on top of the latest accepted work. Because PART 0 already
  merged session this wake, that rebase is normally a no-op ff of the session ref.
  Rationale: with the judge the sole owner of master (D22), the operator committing
  directly on master forced manual fast-forward dances and risked diverging master
  from the integration lineage mid-cycle (the R11 class of bug). Routing operator
  changes through a branch the judge integrates on a known schedule makes master
  advance through exactly one role (the judge) from exactly two sources (accepted
  cycles + the session branch), both merged by the same owner. The judge
  merges/rebases `session` but never commits on it; the operator commits on it but
  never merges it. Wired: judge prompt PART 0 + PART 1 rebase step + ownership block,
  cron message judge bullet, and this decision. The `session` branch + worktree are
  bootstrapped off master; this very D32 change is the first commit on `session`
  (the next judge PART 0 lands it on master — dogfooding the new flow).
- D33 (operator, 2026-10-27): **STATE.json + FANOUT.json become the untracked,
  single-copy CONTROL PLANE; they live only in the central worktree and are never
  committed or merged.** Root cause fixed: STATE/FANOUT were git-tracked, so each
  branch carried its own copy. The collector wrote `awaiting_judge` on
  `cycleN/integration`, but `loop_dispatch.py whoami` runs in the CENTRAL worktree on
  master and read master's STALE copy — so after the D31 self-trigger was removed, a
  scheduled wake never saw that the cycle had advanced to the judge, and the loop
  STALLED at the collect->judge hand-off (observed on cycle 9: integration at
  `awaiting_judge` while the central worktree still read cycle-8 `fanout`, and whoami
  mis-resolved to an already-finished engineer). Fix: `.gitignore` both files,
  `git rm --cached` them, and make every role read/write them IN PLACE at the central
  absolute paths ({ROOT}/progress/STATE.json, {ROOT}/progress/FANOUT.json) with NO
  git add/commit/merge. There is now exactly ONE copy, always current, readable from
  any checked-out branch — so a scheduled wake always sees the true stage and the
  no-trigger cadence (D31) actually works. PROGRESS.md and all source stay tracked and
  versioned as before; only the two control files move off git. Parallel engineers
  flip their own status with a read-modify-write on the single central FANOUT (race
  note unchanged). Wired: .gitignore, dispatcher docstring + path block, judge PART 2
  STATE/FANOUT write, collector step 5, engineer status-flip step. Operator
  observation: this is the design flaw D31 exposed rather than created — the
  self-trigger had been masking it by carrying control implicitly across branches.
- D34 (cycle 9, judge): **Phase 3 breadth opens with `*~` as the first new object;
  parser topology is now trustworthy for mixed-node patches.** Cycle 9 hardened the
  parser's node-index rule to Pd's real rule (every node-creating record advances the
  ordinal; `#X obj`/`#X msg`/`#X floatatom`/`#X symbolatom`/`#X text`/`#X restore` +
  any unrecognised `#X <class>` as a tracked `NodeKind::Placeholder`, never skipped;
  `#N canvas`/`#X connect`/`#X coords`/`#X array`/`#A` are non-nodes), judge-reproduced:
  a new `mixed_node_patch_wires_correctly_under_index_shift` test resolves connections
  correctly and FAILS under the reverted old rule (`left 3, right 5`), so it is
  non-trivial; `test-osc.pd` indices + emitted IR unchanged (byte-identical, 0
  fast-math, native+wasm inf dB). With the mis-wire landmine gone, cycle 10 (K=1) adds
  the FIRST breadth object **`*~` (signal multiply)** — chosen as the smallest honest
  step: a signal binop already emitted inside Slice 0 but never standalone, with an
  hvcc test vector, exercising the just-hardened mixed-node indexing on a real new
  topology. Bar: parse a real `osc~ → *~ → dac~` hvcc patch (or a minimal hand-written
  one, stated), lower `*~` as a recognised object reusing the existing IR binop, wire
  its inlets from the parse, and cluster the render against hvcc's render of the SAME
  patch (native+wasm, ≥90 dB); keep `test-osc.pd` parity green + IR byte-identical (C2).
  No object beyond `*~`; no expr (Phase 5, D26); no Phase-4 move (IR opt/fast-math/LLVM
  bump/libpd). Rationale: breadth now proceeds one object at a time against hvcc, each
  on a patch whose correct output hvcc defines — the same prove-against-known-good
  discipline that de-risked every prior slice, now that the topology under it is sound.
- D35 (cycle 10, judge): **Phase 3 breadth proceeds, but cycle 11 first CONSOLIDATES the
  codegen into one graph-walking pass before adding a second object class.** Cycle 10
  landed `*~` (judge-reproduced: parser-driven `osc~ → *~ 0.5 → dac~` clusters with hvcc
  inf dB native+wasm; test-osc.pd IR byte-identical; perturbed `*~ 0.501` → 53.98 dB so
  the parse is live and the oracle discriminates) — but it did so as a SECOND standalone
  builder (`build_mul_module_from_chain`) parallel to the osc~/dac~ builder, walking only
  the fixed scalar-`*~` chain; the two-signal `*~` (`osc~ * osc~`) form is an explicit
  out-of-scope hard error. The worker honestly named this as debt. Adding each further
  object (`+~`, `-~`, filters, …) as its own bespoke builder does not scale and keeps the
  two-signal form unreachable, so cycle 11 (K=1) generalises to a SINGLE graph-walking
  lowering pass that lowers the three already-proven objects (`osc~`, `*~`, `dac~`) from
  one path driven by the parsed nodes+edges, collapses the two builders into one, and
  makes the two-signal `*~` work as a natural consequence. Bar: BOTH proven patches
  (`test-osc.pd` AND `osc~ 440 → *~ 0.5 → dac~`) stay green + byte-identical, a NEW
  `osc~ * osc~ → dac~` two-signal patch clusters with hvcc (native+wasm, ≥90 dB), and the
  redundant second builder is deleted. No new object CLASS, no expr (Phase 5, D26), no
  Phase-4 move. Rationale: remove the per-object-builder landmine (the honest prerequisite
  the worker itself flagged) BEFORE breadth widens — consolidating what is already proven
  against hvcc, not adding unproven surface. Also recorded: a worker C6 PROCESS lapse this
  cycle — the fragment was written to the central worktree but never committed on the
  worker branch (same class as cycle 8); the judge preserved its content by committing it
  in the judge authoring commit. Accepted because the engineering is real, honest, and
  fully judge-reproduced.
- D36 (cycle 11, judge): **Breadth widens object-by-object through the unified graph-walk;
  cycle 12 adds `+~` (signal add).** Cycle 11 collapsed the two per-chain builders into ONE
  graph-walking lowering pass (`slice0::build_module_from_graph`) and proved the two-signal
  `*~` (`osc~ * osc~`) clusters with hvcc (judge-reproduced inf dB native+wasm; perturbed
  osc~ 111 → −3.01 dB sub-threshold; `test-osc.pd` IR byte-identical; second builder
  deleted, 0 grep hits). With one general path in place, breadth now proceeds one object at
  a time against hvcc. Cycle 12 (K=1) adds **`+~` (signal add)** — the sibling of `*~` —
  through the SAME pass by reusing a plain `fadd` (NO new DSP kernel, 0 fast-math, C2), with
  TWO signal inlets (and signal×scalar for `+~ <k>`), inlets wired from parsed edges exactly
  like `*~`. Bar: a real two-signal `osc~ a + osc~ b → dac~` patch (and a scalar `+~ <k>`
  form if a clean hvcc vector/patch exists) clusters with hvcc's render of the SAME patch
  (native+wasm, ≥90 dB); BOTH proven patches (`test-osc.pd` AND the `*~` patches) stay green
  + byte-identical. `+~` is chosen because it exercises the brand-new two-signal lowering
  path on a second binop with ZERO new infrastructure — if the graph walk is truly general,
  `+~` is nearly free, which is exactly the property cycle 11 was built to deliver, so cycle
  12 is both a breadth step AND a test of the consolidation's generality. No object beyond
  `+~`; no expr (Phase 5, D26); no Phase-4 move (IR opt/fast-math/LLVM bump/libpd, D27/D28);
  no `ci/run.sh`/`harness/*.sh` edit (propose, don't edit — D14/D18). `pdparse.rs` already
  recognises any `#X obj <class>`, so `+~` needs no parser change (not in owns_files; STOP
  and propose if it somehow does).
- D37 (cycle 12, judge): **The arithmetic family finishes next; cycle 13 adds `-~` and `/~`
  through the unified graph-walk.** Cycle 12 added `+~` (signal add) as a single dispatch arm
  reusing a plain `fadd` and judge-reproduced both forms clustering with hvcc (scalar
  `osc~ 440 → +~ 0.5 → dac~` and two-signal `osc~ 440 + osc~ 110 → dac~`, inf dB native+wasm;
  two-signal add = `%add = fadd float %s2, %s218`, genuinely two signals; perturbed osc~ 111 →
  −0.00 dB sub-threshold; `test-osc.pd` + both `*~` patches byte-identical/green; 26/26 tests;
  the `master..integration` `Project/` diff was `slice0.rs` only — no new builder, no `pdparse.rs`/
  `lib.rs`/`main.rs` change). That proved the cycle-11 single pass genuinely general: a new
  signal binop costs one arm + the shared `resolve_binop_right` (`MulRight`→`BinRight`). So
  cycle 13 (K=1) completes the four-operation SignalMath family by adding the last two siblings
  **`-~` (signal subtract, plain `fsub`) and `/~` (signal divide, plain `fdiv`)** through the
  SAME `build_module_from_graph` pass — two signal inlets + signal×scalar, inlets from parsed
  edges, 0 fast-math, no new kernel. Bar: each clusters parser-driven on a real two-signal
  `osc~ a - osc~ b → dac~` / `osc~ a / osc~ b → dac~` patch (and a scalar form if a clean hvcc
  vector/patch exists) against hvcc's render of the SAME patch (native+wasm, ≥90 dB); ALL
  proven patches (`test-osc.pd`, both `*~`, both `+~`) stay green + byte-identical; `/~` MUST
  match hvcc's own divide-by-zero behaviour, not invent a guard hvcc lacks (C1). Grouped
  because `-~`/`/~` are the identical mechanical pattern cycle 12 proved and share one file
  (`slice0.rs`) + one operand-resolution path → two writers on one file is not disjoint, so
  K=1 serial (one worker, both arms). No object beyond `-~`/`/~`; no expr (Phase 5, D26); no
  Phase-4 move (IR opt/fast-math/LLVM bump/libpd, D27/D28); no `ci/run.sh`/`harness/*.sh` edit
  (propose, don't edit — D14/D18); `pdparse.rs` unchanged (already recognises any `#X obj
  <class>`; STOP and propose if a parser change is somehow needed). Also recorded: the C6
  fragment-commit process bar held a SECOND consecutive cycle (fragment committed on the worker
  branch `f38cd71`), the cycle-8/10 lapse remains closed.
- D38 (cycle 13, judge): **The elementary +/−/×/÷ SignalMath arithmetic family is complete;
  cycle 14 moves OFF arithmetic to `sig~`.** Cycle 13 added `-~`/`/~` as dispatch arms (DONE +
  ACCEPTED: two-signal forms cluster with hvcc inf dB native+wasm, `/~` divide-by-zero matched via
  `fcmp oeq + select`). The near-free one-arm-per-binop pattern has run four times — no value in more
  arithmetic. Cycle 14 (K=1) adds `sig~` (constant → signal), the simplest non-arithmetic signal
  object (a `SignalVar`: a `ConstantFP` per sample, no inlet, no kernel), exercising a NEW shape in the
  pass (a source node with a creation arg and no signal inlet). No expr, no Phase-4 move, no object
  beyond `sig~`.
- D39 (cycle 14, judge): **`sig~` proved the graph-walk handles a non-binop constant source; cycle 15
  adds `max~` + `min~`, a NEW comparison-min/max lowering kind.** Cycle 14 added `sig~` (DONE +
  ACCEPTED: `sig~ 0.25 → dac~` and `osc~ 440 * sig~ 0.5 → dac~` cluster with hvcc inf dB native+wasm;
  no-arg default 0 matches hvcc's `SignalVar`; `test-osc.pd` byte-identical, 39/39 tests). Cycle 15
  (K=1) adds the two remaining elementary SignalMath binops `max~`/`min~` through the SAME
  `build_module_from_graph` pass. These are NOT more arithmetic (D38) but a genuinely NEW lowering KIND:
  comparison-min/max. hvcc maps `max~`/`min~` → `SignalMath` max/min (`PdBinopObject.py`); on the
  `HV_SIMD_NONE` path the harness compiles, `__hv_max_f`/`__hv_min_f` are scalar `fmaxf`/`fminf`
  (`HvUtils.h`). The LLVM equivalent is `llvm.maxnum.f32`/`llvm.minnum.f32` (return the non-NaN operand
  when one is NaN, matching `fmaxf`/`fminf`), NOT a naive `fcmp+select` (differs on NaN + signed zero).
  C1 = match hvcc: use the intrinsic, verify it, do NOT invent a compare-select; if the intrinsic is
  unavailable through inkwell 0.4/llvm-sys-110, STOP. Each reuses the shared `resolve_binop_right`, no
  new kernel, 0 fast-math. Grouped (identical mechanical pattern, share `slice0.rs` + one operand path
  → two writers on one file not disjoint → K=1 serial). Completes the SignalMath binop family and
  unlocks the `clip~` abstraction. No object beyond `max~`/`min~`, no `clip~` expansion yet, no expr
  (Phase 5, D26), no Phase-4 move (D27/D28).
- D40 (cycle 15, judge): **The SignalMath binop family is complete; cycle 16 takes the first real step
  on the `clip~` abstraction by expanding it to its `max~ $1 → min~ $2` composite.** Cycle 15 added
  `max~`/`min~` via `llvm.maxnum.f32`/`llvm.minnum.f32` (DONE + ACCEPTED, judge-reproduced: two-signal
  + scalar forms cluster with hvcc inf dB native+wasm; `%max = call float @llvm.maxnum.f32(float %s2,
  float %s218)`, two SSA operands; discrimination perturbed osc~ 441 → 0.92 dB sub-threshold;
  `test-osc.pd` IR byte-identical, 45/45 tests; `src` diff `slice0.rs` only; C6 fragment-commit bar
  held a 5th cycle). With both `max~` and `min~` proven, the natural next step in hvcc dependency order
  is the **`clip~` abstraction** — hvcc's `clip~` is a Pd sub-canvas abstraction (`clip~.pd`) whose body
  is `max~ $1` (lower) → `min~ $2` (upper), i.e. `clip(x,lo,hi) = min(max(x,lo),hi)`, defaults
  lower=0/upper=1. A full abstraction loader needs three new capabilities (sub-canvas load, `$N`
  creation-arg substitution, inlet~/outlet~ pass-through) — larger than one cycle. So cycle 16 (K=1)
  takes the SMALLEST honest first step: lower `clip~ <lo> <hi>` by EXPANDING it in the graph-walk to the
  already-proven `max~ <lo> → min~ <hi>` chain (treat `clip~` as a recognised COMPOSITE the pass
  rewrites into the two existing binop arms with args bound to lower/upper), WITHOUT yet building a
  general abstraction loader. The worker MUST verify hvcc's actual `clip~.pd` expansion and MATCH the
  bound order + defaults exactly (C1: `max~` lower first, `min~` upper), prove it against hvcc's
  `test-clip.pd` (`sig~ 2 → clip~ -0.7 1.1`, a DC clamp to 1.1) PLUS an osc~-driven `clip~` patch whose
  signal crosses both bounds, and keep all anchors green + byte-identical. A minimal `pdparse.rs` change
  to carry both creation args on the node is plausibly in scope this time (unlike pure `#X obj`
  recognition); keep it minimal, STOP+propose if it grows. If the hardcoded composite expansion turns
  out to need the general sub-canvas loader even for this one object, STOP and report — the honest
  deliverable is then the smallest piece of the loader that lowers `test-clip.pd` with the gate green.
  No object beyond `clip~`, no GENERAL abstraction loader, no expr (Phase 5, D26), no Phase-4 move
  (D27/D28), no `ci/run.sh`/`harness/*.sh` edit (propose, don't edit — D14/D18). K=1 serial.
- D41 (cycle 16, judge): **`clip~` ACCEPTED; D40's bound-order wording CORRECTED; cycle 17 adds a
  standalone `phasor~ <f>` source.** The cycle-16 worker found — and the collector and judge each
  independently re-read — that hvcc's real `pd2hv/libs/pd/clip~.pd` is `inlet~ → min~ $2 → max~ $1 →
  outlet~` (`#X text` lines count as objects: 6=`min~ $2`, 7=`max~ $1`, connects `0→6→7→3`), i.e.
  `clip(x,lo,hi) = max(min(x,hi),lo)`, NOT the `min(max(x,lo),hi)` D40/TASKS stated. They agree for
  lo ≤ hi and differ for lo > hi (hvcc yields lo). The worker implemented hvcc's real order (C1 outranks
  the task wording); the judge rules the two "max~ lower first" DoD bullets MET IN SUBSTANCE — the bar
  was always hvcc parity, and the inverted-bounds patch proves it empirically (inf dB vs hvcc). Lesson for
  task authoring: the judge must read the oracle file itself before writing an expected expansion into a
  task (do not paraphrase from memory). Judge-reproduced on fresh patches (`sig~ 2 → clip~ -0.7 1.1`,
  `osc~ 330 → clip~ -0.3 0.6`, `clip~ 0.4 -0.2`, no-arg `clip~`): all inf dB native+wasm; discrimination
  (upper 0.55 vs 0.6) 23.57 dB; IR `minnum(%s2, hi)` → `maxnum(%min, lo)`; 0 fast-math; test-osc.pd
  native+wasm IR byte-identical; 50/50 tests; merged to master `83c8292`. `clip~` control inlets
  (runtime bounds) remain unsupported (hard error). **Cycle 17:** standalone `phasor~ <f>` (constant
  frequency, k-rate `SignalPhasor`) as a SOURCE node — the prerequisite for hvcc's `test-wrap.pd`; then
  cycle 18 = `wrap~` (`x − floor(x)` via hvcc's `__floor~f` + `-~`). K=1. Same scope fences as D40.
- D42 (cycle 17, judge): **standalone `phasor~ <f>` ACCEPTED; cycle 18 = `wrap~`.** Judge independently re-read
  hvcc `phasor~.pd` (`@hv_obj phasor $1`, default 0), `HLangPhasor.reduce` (`__phasor~f` iff inlet-0 connection format
  `f_`/`fc`, else `__phasor_k~f`), `HvSignalPhasor.c` `sPhasor_k_init` (zero phase) + HV_SIMD_NONE `updateFrequency`
  (`inc = (int32)(f*(2^32/sr))`) and `.h` `__hv_phasor_k_f` (output before advance) — the worker's account and the cycle-17
  TASKS text both match (no C1 divergence this time; D41's read-the-oracle-first lesson worked). Note: hvcc keeps a CONTROL
  edge into inlet 0 on the k-rate path (runtime frequency messages); pdlang errors on ANY edge into phasor~ — conservative
  and honest, logged as not-yet-supported, not a parity defect. Judge-reproduced on six fresh patches (`phasor~ 523`,
  `phasor~ 3 → *~ 1.7`, `phasor~ 100 −~ phasor~ 777`, `phasor~ 0.1 → *~ 1000`, `phasor~ 300 → clip~ 0.2 0.7`,
  `phasor~ 300 → *~ 2 → -~ 1` + `osc~ 200` on R): all inf dB native+wasm, hvcc self-consistent; discrimination 524 vs 523 Hz
  3.01 dB; IR ramp `lshr/or/bitcast/fsub/add`, 0 fast-math; test-osc.pd native+wasm IR byte-identical; `ci/run.sh full`
  EXIT 0 on integration and on master post-merge (56/56). Merged master `40da17f`. **Cycle 18:** `wrap~` as a composite
  `x − floor(x)` (new elementary unary `Signal::Floor` → `llvm.floor.f32` = hvcc `floorf`, + existing two-signal `-~`),
  proven on hvcc's verbatim `test-wrap.pd`. K=1. Same scope fences as D40/D41.
- D43 (cycle 18, judge): **`wrap~` ACCEPTED; worker's creation-arg divergence UPHELD; cycle 19 = `lop~ <f>`.** Judge
  independently re-read hvcc `wrap~.pd` (`0→1:0`, `0→2:0`, `1→2:1`, `2→3:0`), `heavy.ir.json` `__floor~f`, `SignalMath.py`
  `__hv_floor_f`, `HvMath.h` HV_SIMD_NONE `hv_floor_f(bIn)`, `HvUtils.h` `floorf` — TASKS facts correct (D41 lesson held a
  second time). The worker MEASURED that hvcc silently ignores `wrap~` creation args and made pdlang ignore them (TASKS
  Do-5 explicitly allowed this branch); judge confirmed with a fresh `wrap~ 9 foo` patch → inf dB vs hvcc native+wasm.
  Judge-reproduced: hvcc's VERBATIM `tests/pd/signal/test-wrap.pd` + FRESH `phasor~ 137 *~ 7.3`, `osc~ 300 *~ -2.7`,
  `sig~ -3`, `sig~ -0.0001`, fan-out to wrap~ AND dac~ (render step identical on both channels = one phase advance),
  `wrap~ → -~ 0.3 → wrap~`, `wrap~ → clip~ 0.2 0.8` — all inf dB native+wasm, hvcc self-consistent; discrimination
  `*~ 7.2` vs `7.3` 8.14 dB; one `llvm.floor.f32` per wrap~, one phase store per phasor, 0 fast-math; test-osc.pd
  native+wasm IR byte-identical (0 `floor`); `ci/run.sh full` EXIT 0 on integration and master post-merge (61/61).
  Merged master `004655d`. **Cycle 19:** `lop~ <f>` as a composite over a new internal stateful `Signal::RPole`
  (`y = x·k − (k−1)·y₋₁`, state slot per node, init 0), k from the runtime sr at init in hvcc's float order. This opens the
  FILTER tier of the dependency order (signal math → filters → tables/delays → control → MIDI). Rationale for lop~ before
  `noise~`/`phasor~`-signal: it is a self-contained new lowering KIND (per-sample feedback state) with no control-runtime or
  RNG-determinism dependency; hvcc's verbatim test-lop.pd needs `noise~` and is deferred until noise~ lands. K=1.
- D44 (cycle 19, judge): **`lop~ <f>` ACCEPTED; cycle 20 = `hip~ <f>`.** Judge independently re-read hvcc `lop~.pd`
  (`@hv_arg $1 fc float 22050`, msg `6.28319 $1` → `/`, `clip 0 1`, `- 1` → `sig~` → `__rpole~f` inlet 1),
  `HvSignalRPole.h` HV_SIMD_NONE (`*bOut = bIn0 - bIn1 * o->ym; o->ym = *bOut;`) and `HvSignalRPole.c` (`ym = 0.0f`):
  TASKS facts and the worker's account (MIN-then-MAX clip, guarded divide, `fc·w` order, loadbang at t=0 → k in effect
  from sample 0) match; no C1 divergence (D41 lesson held a third time). `ci/run.sh full` (env -i) EXIT 0 on integration
  `111813e` and on master post-merge `859f8af`: 69/69, native+wasm inf dB; test-osc.pd native+wasm IR byte-identical to the
  committed references. Eleven FRESH judge patches — `phasor~ 137→lop~ 333`, `lop~ 777.7` (non-integer fc),
  `lop~ 0`/`lop~ -50` (k clips to 0; silent on both sides — degenerate, recorded as vacuous not as evidence), `lop~ 100000`,
  3-stage cascade `3000→700→150`, `lop~ 800→*~ 4→clip~`, `phasor~ 90 *~ 3→lop~ 60→wrap~`, `osc~ 100 +~ sig~ 0.5→lop~ 50`,
  parallel `lop~ 200 (L)/lop~ 2000 (R)` off one osc~, lop~ fanned into `*~ 0.5` and `+~` — all inf dB native+wasm, hvcc
  self-consistent; discrimination `lop~ 441` vs `lop~ 440` = 55.76 dB; inlet-1 edge and `lop~ abc` hard errors reproduced;
  0 fast-math in every judge .ll. Process note: rustfmt + clippy are now INSTALLED on the host, so `ci/run.sh quick` runs
  `cargo fmt --check` and `clippy -D warnings` for real (previously `[skip]`) — the gate got stricter; the worker kept
  hvcc's literal `6.28319` (not TAU) with a scoped `allow(clippy::approx_constant)`, correct for parity. New risk R13
  (state in whole-render allocas). Merged master `859f8af`. **Cycle 20:** `hip~ <f>` — reuses RPole (b = −c) and adds an
  internal zero-init one-sample delay (`__del1~f` inside `rzero~`) and a k-rate gain `(c+1)·0.5`; its coefficient order
  differs from lop~ and must be confirmed from hvcc's generated C. Chosen over `noise~` because noise~'s seed comes from a
  control `random` at loadbang (per-build seed → oracle/harness determinism work), whereas hip~ is self-contained. K=1.
- D45 (cycle 20, judge): **`hip~ <f>` ACCEPTED; cycle 21 = `noise~` with a seed-pinned oracle.** Judge independently re-read
  hvcc `hip~.pd` (`@hv_arg $1 fc float 0 false`; `max 1`, `* 6.28319`, `/` sr, msg `1 $1` → `-`, `clip 0 1`, `t a a` → `+ 1`/`* 0.5`
  gain and `* -1` → `__rpole~f` inlet 1), `rzero~.pd` (`x − __del1~f(x)·a`), `HvSignalDel1.h` HV_SIMD_NONE (`*bOut = o->x; o->x =
  bIn0;`) and `HvSignalDel1.c` (`o->x = 0.0f`): TASKS facts and the worker's account match; the one noted difference (hvcc keeps
  rzero~'s `*~ 1` as a real multiply, pdlang omits it) is an exact identity and renders are bit-identical — accepted, not a C1
  violation. `ci/run.sh full` (env -i) EXIT 0 on integration `b4fe7e5` (fmt + clippy + 77/77, native+wasm inf dB, test-osc.pd IR
  byte-identical native+wasm); master post-merge `27d17fc` has an identical tree. Fourteen FRESH judge patches (`phasor~ 137→hip~
  333`, `hip~ 777.7`, `hip~ 0`, `hip~ -50`, `hip~ 100000`, `osc~ 5000→hip~ 9000`, 3-stage cascade, `hip~ 400→lop~ 1500`, `hip~ 800→*~
  4→clip~`, `phasor~ 90→hip~ 60→wrap~`, `osc~ 100 +~ sig~ 0.5→hip~ 50`, parallel lop~ L / hip~ R, hip~ fan-sum, `hip~ 440`) all inf dB
  native+wasm, all non-silent (max|x| 0.4999–1.4948); discrimination hip~ 441 vs 440 = 55.52 dB; inlet-1 + non-numeric hard errors
  reproduced; lop~ IR (cycle-19 judge patch set + test-osc/test-wrap, native+wasm) byte-identical to the cycle-19 binary (30/30 cmp);
  0 fast-math. **Cycle 21: `noise~`.** Chosen because test-lop.pd, test-hip.pd and test-noise.pd are ALL gated on noise~ — the
  highest-leverage step toward "pdlang passes hvcc's tests/pd/** vectors" (G1). Its blocker is oracle determinism, not DSP: hvcc's
  `random` draws a Python seed per build. D45 therefore AUTHORISES the cycle-21 worker to add an OPT-IN seed pin to
  `harness/harness.py` (default behaviour unchanged; ci/run.sh, harness/*.sh, shims still off-limits). C1 is untouched: the oracle
  stays SNR-cluster over N rebuilds; pinning only removes a known source of build-to-build input variation. K=1 (the noise~ proof
  depends on the pin).
- D46 (cycle 21, judge): **`noise~` ACCEPTED (merged master `1cb49e6`); cycle 22 = `bp~ <fc> <q>` over an internal biquad.**
  Judge re-ran `ci/run.sh full` (env -i) on integration `609c89c`: EXIT 0, fmt + clippy, 84/84, test-osc.pd native+wasm inf dB, IR
  byte-identical to the committed refs. Re-read hvcc `noise~.pd`, `HLangRandom.reduce` (`random.uniform(-2147483647, 2147483648)`) and
  `HvControlRandom.c` (`state = seed?seed:1`; `(u64)state·279470273 % 4294967291`; `(state>>9)·1.1920929e-7f`): match the worker's
  evidence. Fresh judge runs (own runner, pins the worker never used): VERBATIM test-noise.pd pins 999 + 424242, test-lop.pd pin 31,
  test-hip.pd pin 12345, three noise~ in one patch (file-order seed binding, beyond the worker's two), noise~→hip~→lop~→*~→clip~,
  noise~ AM by phasor~ → wrap~/-~, noise~ fan to max~/min~→lop~/hip~, noise~ /~ sig~ → -~ — all inf dB native+wasm, hvcc seeds identical
  across 4 builds, renders non-silent. Unpinned hvcc test-noise.pd −3.02 dB intra-cluster (the pin is needed); discrimination: seed off by
  one −3.00 dB, permuted 3-seed order −3.02 dB. Prior anchors: 33 patches × native+wasm IR byte-identical to master `84e34db`'s binary
  (66/66). Errors: inlet edge, missing seed, wrong seed count — all reproduced. The worker's deviation from TASKS Do-6 (creation args
  IGNORED, not a hard error) follows hvcc and is ACCEPTED (C1 over TASKS text). The seed pin is a harness-side input fix, not a change
  to the oracle (C1: still SNR-cluster over N rebuilds). **Cycle 22: `bp~`** — chosen over `s~`/`r~` (test-send_receive.pd) and
  `delwrite~`/`delread~` (test-delwrite.pd) because it reuses noise~ for a verbatim test, is a self-contained composite like lop~/hip~,
  and its biquad primitive is the prerequisite for `biquad~`/`vcf~`. New risk R14 (CI covers one patch) recorded with a gate-extension
  proposal for the operator. K=1 (one object, one file set).
- D47 (cycle 22, judge): **`bp~` ACCEPTED (merged master `a98aed1`); cycle 23 = signal `s~`/`r~`.**
  Judge re-ran `ci/run.sh full` (env -i) on integration `aa3f6f5`: EXIT 0, fmt + clippy, 91/91, test-osc.pd native+wasm inf dB, IR
  byte-identical to the committed refs. Re-traced hvcc `bp~.pd` wire-by-wire (biquad inlets ordered by x: x→0, b0→1, a1→4, a2→5, b1/b2
  unconnected), `sBiquad_k_onMessage`, `HvControlBinop` POW guard, `HvControlUnop` COS: match the worker's evidence. Fresh judge runs:
  VERBATIM test-bp.pd pins 77 + 314159, a noise~ bp~ cascade, very low fc, negative q (→0.001, min-1 clip), one-arg bp~ → clip~, two bp~
  L/R incl. a clipping fc, DC + osc~ into a high-Q bp~ — all inf dB native+wasm, non-silent. Discrimination: q 11 vs 10 = 20.62 dB, q
  10.01 vs 10 = 60.18 dB, wrong noise seed −3.00 dB. `powf(r,2)` vs `r·r` bit-equal on every float in [1, 65536) (judge) and (0,1]
  (worker). Unstable negative-fc bp~: exact for 1920 samples, then both sides overflow (metric undefined, recorded). Prior anchors 76/76
  IR+object identical to master `6ed5328`. Divergences (pow→mul, omitted `/` guard, coefficients in IR at init) ACCEPTED; the wasm cosf
  exposure → R15. **Cycle 23: `s~`/`r~`** — the only remaining verbatim signal test that needs neither control-rate messages nor delay
  buffers; hvcc lowers it to a signal var, so the one open question (current vs previous sample) is decided by hvcc's generated C. The
  R13 state-ABI cycle is the expected next step after it (before delays/tables). K=1 (one feature, one file set).
- D48 (cycle 23, judge): **signal `s~`/`r~` ACCEPTED (merged master `fd07f25`); cycle 24 = the R13 persistent-state ABI (additive).**
  PART 0: `session` == master `3f208d1` (no-op). Judge re-ran `ci/run.sh full` (env -i) on integration `123e4a5`: EXIT 0, fmt + clippy,
  101/101, test-osc.pd native+wasm inf dB, IR byte-identical to the committed refs. Read hvcc's GENERATED `process()` for a fresh 3-name
  chain registered in reverse order: two delayed reads + two alias reads, as `SendRecvPlan` predicts. Fresh judge patches, all inf dB
  native+wasm, non-silent: verbatim test-send_receive.pd, the chain in both registration orders (renders differ by 25.11 dB from each other —
  discrimination), 2 sends reversed with mixed spellings → bp~, `send~` read by `r~` + `receive~`, feedback with `r~` first, L-only dac~.
  noise→hip~ feedback (pins 7, 424242) = 136.93/136.48 dB: traced to hvcc's `fma_replacement` (fmaf) vs pdlang fmul+fadd, reproduced
  WITHOUT s~/r~ at 151.20 dB → R16 (pre-existing, not a cycle-23 defect). Hard errors (3 sends, edge into r~, orphan r~) reproduced.
  Prior anchors 80/80 IR+object identical to master `3f208d1`'s binary. Rulings (C1): per-r~ file-order-dependent semantics ACCEPTED
  (follows hvcc's generated C over the TASKS single-choice framing); 2-send sum + feedback ACCEPTED (verified in hvcc C); orphan r~ hard
  error ACCEPTED (conservative; hvcc drops it); unconnected dac~ inlet = 0.0 ACCEPTED (hvcc zeroes O0/O1; required by the verbatim test).
  **Cycle 24: R13 ctx ABI** — chosen over R16 (bit-identity of an already-passing path) and delays/tables (which need the ABI first); made
  ADDITIVE under a new subcommand so the oracle path, existing shims and every anchor's IR stay untouched and the new path is proven
  bit-identical against them. K=1 (the refactor spans slice0.rs's single allocator).
- D49 (cycle 24, judge): **additive persistent-state ABI ACCEPTED (merged master `39631b0`); cycle 25 = K=2: R18 fan-in ‖ R17 ARM ABI.**
  PART 0: `session` == master `2660012` (no-op). Judge re-ran `ci/run.sh full` (env -i) on integration `0a3c688`: EXIT 0, fmt + clippy,
  107/107, test-osc.pd native+wasm inf dB, IR byte-identical to the committed refs. Own baseline (`git archive 2660012`) vs integration
  binaries: 47 anchors (40 TEST_*_PD + 7 verbatim, noise seeds from `--print-hvcc-seeds`) × {mul, mul-wasm} `.ll`+`.o` 94/94 identical,
  patch-less render-emit/-wasm/-arm 3/3. Own driver (`jdrv.c`, not the worker's shim; ctx prefilled 0xFF): plain, random partitions 1..1100,
  two ctxs with DIFFERENT random partitions interleaved, re-init after 37 % of the stream — all cmp-identical to the render-emit-mul render on
  47/47 anchors native; ctx-wasm cmp-identical to mul-wasm 47/47; `harness.py --n 4` inf dB native AND wasm 47/47 (noise ones `--hvcc-seed 1`),
  non-silent except TEST_SIG_NOARG (0 by construction). Discrimination reproduced (re-init per block): test-osc −2.99 dB, test-lop −3.46 dB.
  0 fast-math in every ctx `.ll`. ARM: worker's soft-float finding confirmed AND widened (f64/D32 instructions) → **R17**. A fresh judge mix
  patch exposed **R18** (fan-in, pre-existing, ctx == render). Concurrent harness collisions in the judge's own runs → **R19**.
  **Cycle 25: K=2**, justified by DISJOINT files (w1: `Project/src/slice0.rs` + its evidence; w2: `Project/src/lib.rs`, `Project/src/main.rs`, ARM refs +
  docs) and no intra-cycle dependency. R18 first because a silently wrong render is a G1 correctness defect on every object; R17 because the
  ctx ABI's main consumer (OWL) cannot execute today's objects.
- D50 (cycle 25, judge): **fan-in (R18) + ARM hard-float ABI (R17) ACCEPTED (merged master `85fd68c`); cycle 26 = R16 fma_replacement, K=1.**
  PART 0: `session` == master `846aad6` (no-op). Judge re-ran `ci/run.sh full` (env -i, own scratch) on integration `0c21db6`: EXIT 0, fmt +
  clippy ran, 114/114, test-osc.pd native+wasm inf dB, IR byte-identical to the committed refs. Own sweep (`jsweep.py`, own baseline from `git
  archive 39631b0`): 47 anchors × {mul, mul-wasm, ctx, ctx-wasm} `.ll`+`.o` + patch-less render-emit/-wasm = **380/380 identical**; fresh
  `render-emit-arm` == committed `pdlang_render_arm.{o,ll}`. Own fan-in patches (`jfan.py`, not the worker's): `j_order` (3-edge
  mixed-magnitude dac~ L; 4-edge dac~ R with a binop and an `r~` source), `j_order_perm` (same graph, different connect order), `j_binops`
  (`*~` both inlets, lop~/hip~/bp~/clip~/wrap~ fan-in, 18 fadds), `j_sendnoise` (seeded noise~, `s~` fan-in, `r~` source, identity `*~ 1`
  with 3 left edges): **inf dB native, wasm and ctx-native on all 4**, ctx == render cmp native+wasm; the two connect orders render **−7.78 dB**
  apart and each matches hvcc (order is real and reproduced); cycle-24 binary −170.79 / −165.35 / 0.97 dB, and refuses the s~ fan-in. Hard
  errors reproduced (signal into inlet 1 of `*~ 0.5`, edge into `sig~`). ARM: 7 patches × render + ctx → AAPCS VFP / VFPv4-D16 / SP, 0 `.f64`,
  0 d16+, sr in d0, hard-float link 14/14; cycle-24 ctx object refused; the unit test FAILS with `ARM_FEATURES="+vfp4"` restored (judge
  negative run). Rulings: the new `render-emit-mul-arm` subcommand KEPT (small, reuses the render path, needed to check render objects per
  patch); `sig~` inlet hard error ACCEPTED (conservative; was silently ignored); the w1 serial-run process deviation (spawn refused by
  governance) ACCEPTED — ownership held. **Cycle 26: R16** chosen over `delwrite~`/`delread~` (needs loadbang-time table resize = control-rate
  design + an sr-dependent ctx size) because fan-in made the fused pattern common and it is a self-contained, oracle-checkable change. K=1
  (one file).
- D51 (cycle 26, judge): **hvcc `fma_replacement` (R16) ACCEPTED (merged master `b94e7ad`); cycle 27 = K=2: w1-unops ‖ w2-wasmfma (R20).**
  PART 0: `session` == master `595cbe9` (no-op). Judge re-ran `ci/run.sh full` (env -i, own scratch `j26/ci`) on integration `9b0efe7`: EXIT 0,
  fmt --check + clippy ran, 119/119, test-osc.pd native+wasm inf dB, the build's test-osc `.ll` native+wasm `cmp` == committed refs. Own
  baseline (`git archive 85fd68c`) vs integration binaries, own `jsweep.py`: 47 anchors × {mul, mul-wasm, ctx, ctx-wasm} `.ll`+`.o` + patch-less
  render-emit/-wasm/-arm = **191/191 identical**. Own probes (`jprobe.py`, 5 fresh patches: two-signal `*~` into `+~`; seeded noise `*~ 0.25`
  into `+~` right inlet + `*~ → -~:0` fms; 3-stage chain incl. the bipolar-saw `*~ 2 → +~ -1` into hip~/dac~; `*~` fan-out beside a fan-in add
  fed by an fma; `r~`-fed `*~ → +~`): pdlang `llvm.fma.f32` count == hvcc `__hv_fma_f` count 5/5; **inf dB** render+ctx × native+wasm on all
  5, ctx == render cmp; 85fd68c 149.72 / 121.05 / 151.47 dB on the three patches whose product is inexact (inf on the two whose `*~ 0.25` /
  `*~ 0.5` product is exact — expected). 0 fast-math flags. ARM render+ctx on 3 patches: `vfma.f32` == IR fma count, 0 `bl fmaf`, 0 `.f64`,
  0 d16+, VFPv4-D16 / SP / AAPCS VFP, hard-float link 6/6. hvcc HeavyGraph.py:693-741 + HvMath.h:737-787 re-read: `__hv_fms_f` NONE =
  `(bIn0*bIn1)-bIn2` (two roundings) — the worker's no-rewrite for fms is correct. Worker's wasm `fmaf` finding REPRODUCED with an
  independent generator → **R20**. **Cycle 27: K=2**, justified by DISJOINT files (w1: `Project/src/slice0.rs`, `Project/src/pdparse.rs`, its
  evidence; w2: `Project/src/lib.rs`, new `Project/src/wasmfma.rs`, the wasm refs `harness/evidence/pdlang_render_wasm.{ll,o,objdump.txt,wasm}`,
  its evidence) and no intra-cycle dependency (w1's new objects reach w2's pass only at merge; the judge verifies the merged tree).
- D52 (cycle 27, judge): **unops + `cos~` ‖ R20 wasm CR fma ACCEPTED (merged master `4b94230`); R20 CLOSED; R21/R22/R23 NEW; cycle 28 = K=1.**
  PART 0: `session` == master `6767efd` (no-op). Judge re-ran `ci/run.sh full` (env -i, own scratch `j27/ci`) on integration `8561953`: EXIT 0,
  fmt+clippy, 129/129, test-osc native+wasm inf dB, CI test-osc `.ll` native == ref, wasm `.ll` == re-baselined ref. Own sweep (`jsweep.py`,
  `git archive` b94e7ad vs 8561953): 47 anchors × {mul, ctx, mul-arm, ctx-arm} `.ll`+`.o` + patch-less native/arm = 190/190 identical; 94 wasm emits
  identical or differing ONLY by `llvm.fma.f32` → `@pdlang.fmaf.cr` (+ helper body, attribute renumbering); patch-less wasm likewise and == the
  committed ref. Own probes (`jprobe.py`, 6 fresh patches: abs~ of `osc~ ×3 −1` + bipolar saw; exp~ over [−4,4] + exp~ of a fan-in; sqrt of
  `abs~ (osc~ ×9)` + slow phasor; cos~ of `osc~ ×3.7` (wrap~ range) + cos~ → `*~ 0.7 → +~ 0.1`; cos~ fan-in + exp~ of cos~; sqrt → cos → abs chain
  + abs~ of a two-signal `*~` fan-in): native render + ctx **inf dB 6/6**, wasm render + ctx inf 4/6 and 176.37 / 180.06 dB on the exp~ ones;
  pdlang fma == hvcc `__hv_fma_f` 6/6 (2/2/2/7/6/7); 0 fast-math; wasm 0 `llvm.fma.f32` calls, `@pdlang.fmaf.cr` == fma count; non-silent.
  Inlet-1 edges into abs~ / cos~ → hard error (rc 15). cos~ constants in `cos_expansion` == `libs/pd/cos~.pd`. ARM (4 patches × mul/ctx): 0 `.f64`,
  0 d16+, `vfma` == IR fma, `vabs`/`vsqrt`, `expf` `R_ARM_THM_CALL`, 0 `fmaf`, hard-float link 8/8. Own triple sweep (`fma/drv.c`, 10,010,648
  triples: 4e6 near-halfway, 2e6 cancellation, 3e6 random bits, 1e6 subnormal-range, 10,648 specials; FNV hash of inputs identical across the
  4 builds): helper wasm -O2 / -O0 **0 value mismatches** vs glibc (NaN payload-only 145 / 65), stock wasi `fmaf` 18,706 (18,704 halfway, 2 random,
  max 1 ulp). Not re-run: discrimination of the new objects (w1: 138 / 156 dB), wasm ns/sample (w2: ~1.7×).
  **Oracle-policy note → OPERATOR QUESTION (non-blocking).** C1 says parity is per-target, but the harness's wasm leg compares pdlang-wasm to hvcc
  built NATIVELY with gcc/glibc. A per-target reading would compare to hvcc built with wasi-sdk, whose `fmaf`/`expf` are the very libm calls R20/R21
  are about. The R20 fix (IEEE-correct fma, identical across native/ARM/wasm, no dependence on a target libc) is accepted either way — it is the
  correct result, it is what the existing oracle measures as inf dB, and G2's "same IR, three targets" favours target-independent semantics.
  For R21 (expf) the judge does NOT authorize a pdlang CR expf (chases glibc, not hvcc). Operator: should the wasm oracle stay hvcc-native, or
  become hvcc-on-wasi? Until answered, the native-hvcc oracle stands and R21 is recorded as > 90 dB, not bit-identical.
  **Process.** The cycle-27 dispatch wake's `spawn_run` was refused by governance ("capability disabled"), so K=2 ran serially across ticks (w1 in
  the dispatch session, w2 on a later tick) — ACCEPTED (cycle-25 precedent; ownership respected, each worker only its own files). **Cycle 28 K=1**
  (R23 alloca hoist + `sqrt~` + stale native `.o` ref, all `Project/src/slice0.rs` / evidence): no disjoint second task worth parallelism (R21 waits
  on the operator, R22 is Phase 4, R14 is operator-pending).
- D53 (cycle 27, judge, same wake as D52): **operator's `docs/BACKLOG.md` rule adopted; cycle 28 re-planned to `sqrt~` + `rpole~`/`rzero~`/
  `rzero_rev~` (K=1).** The operator committed `docs/BACKLOG.md` + a `loop_dispatch.py` prompt change on `session` at 07:34Z — AFTER this wake's
  PART 0 no-op. PART 1's `git rebase master session` replayed it onto the judge commit (`97ad0ca`); the judge then fast-forwarded master to it
  (`git merge --ff-only session`) so the operator change lands BEFORE the cycle is authored (D32's intent; a second, ff-only integration, not
  a commit on `session`). Per the new rule, R21 (wasi expf), R22 (wasm fma perf), R23 (render-loop alloca) and the stale native `.o` ref are
  real but not urgent/on-focus → BACKLOG B1–B4; the first draft of cycle 28 (R23 + `sqrt~` + refs, written earlier in this wake as D52's
  plan) is superseded: cycle 28 = Phase-3 breadth only (`sqrt~` + the three raw real filters), all in `Project/src/slice0.rs` → K=1.
- D54 (operator, 2026-10-28 — answers the D52 oracle question): **the wasm oracle becomes hvcc-on-wasm, built with emscripten.**
  The baseline wasm audio is produced by compiling hvcc's generated C with **emscripten/emcc** (not wasi-sdk, not native gcc/glibc) and running
  it. pdlang-wasm parity (G1 wasm leg, C1 per-target) is then measured against THAT render. Native and ARM oracles are unchanged.
  - Toolchain (verified present by the operator session, nothing to install): Docker image `owlprogram:develop` ships emsdk at `/opt/emsdk`
    (`emcc` 6.0.13, `/opt/emsdk/upstream/emscripten/emcc`; emsdk's own `node` is in the image). Host wasmtime v13 is at
    `~/.local/wasm-toolchain/wasmtime-v13.0.0-x86_64-linux/wasmtime`. Installing emsdk on the dev machine is also acceptable if Docker is awkward;
    record the exact version either way (TOOLCHAIN.md) and pin it.
  - Suggested shape (the judge/engineer decide the details): `emcc -O2 -sSTANDALONE_WASM` (or node-run output) of hvcc's C + the existing
    render driver, run under the same harness `--candidate`/reference contract and geometry; keep the native-hvcc wasm comparison available as a
    secondary number during the transition so the switch is auditable.
  - Consequences to re-evaluate when the new oracle lands: R20's correctly-rounded fma helper (keep if emcc's `fmaf` is also CR — measure; if
    hvcc-on-emcc differs, parity is against hvcc-on-emcc), BACKLOG B1/R21 (`expf` — likely resolves or reframes against emcc's libm), and every
    existing wasm `inf dB` row in COMPLIANCE-MATRIX must be re-proven against the new oracle before it is claimed again (C6).
  - Operator measurement (2026-10-28, `harness/evidence/operator-emcc-fmaf/`): 2,000,002 near-halfway triples (+ the two rust-lang/libm#263
    known-bad triples) vs glibc `fmaf`: **emcc 6.0.13 `fmaf` 0 mismatches** (node and `-sSTANDALONE_WASM` under wasmtime v13); **wasi-sdk-12
    `fmaf` 7,705 mismatches** incl. both #263 triples. The bug is musl's pre-1.2.3 `fmaf` (FE_TOWARDZERO recompute, a no-op on wasm); wasi-libc
    took musl 1.2.3 in May 2022 (commit 5d8a140), after wasi-sdk-12. Known + fixed upstream — nothing to file. Hence under the emcc oracle the
    pdlang CR helper still agrees bit-for-bit (both are correctly rounded); it is kept for correctness, and B2 (its call cost) could later be
    removed by linking a fixed libc `fmaf` (newer wasi-sdk or emcc's) instead.
  - Priority: this is an **oracle-correctness** change, not backlog — schedule it in the next cycle the judge authors (it may run alongside
    breadth only if file ownership is disjoint).
- D55 (operator, 2026-10-28): **toolchain modernisation is high priority — BACKLOG B6 (supersedes D28's "LLVM bump deferred to Phase 4").**
  Stop working against very old tools and libraries: upgrade LLVM, inkwell, wasi-sdk, the ARM toolchain, wasmtime and the other
  dependencies to recent releases, most likely via a pinned build container because the AL2 host's glibc 2.26 is what forces
  the old pins. Schedule it in the next cycle the judge authors (it may be split over consecutive cycles). Its definition of
  done is in BACKLOG B6. Relationship to D54 (emcc wasm oracle): the two can share the container and should be sequenced so
  wasm parity is only re-proven once.
- D56 (cycle 28, judge): **`sqrt~` + user `rpole~`/`rzero~`/`rzero_rev~` ACCEPTED (merged master `66b7146`); cycle 29 = K=2: w1-toolchain ‖ w2-emcc-oracle.**
  PART 0 fast-forwarded master to the operator's `session` (D54/D55 commits `9d9d518`..`f7d0b4b`); master had therefore diverged from
  `cycle28/integration`, so the judge reconciled (merge master → integration `791dde0`, `ci/run.sh full` EXIT 0 on the reconciled tree) before the
  ACCEPT merge. The worker's re-pointing of `lop_out_of_scope_is_error` / `hip_out_of_scope_is_error` to `cpole~`/`czero~` is ACCEPTED (the old
  assertion became false by design). Its support for unconnected coefficients (verified from generated C, measured inf dB by the judge on j5) is
  ACCEPTED. Cycle 29 follows the operator's High-priority rule: B6 must start now, and D54 asks to be scheduled now; B6's suggested split is
  adopted with one change: the container carries ALL recent tools from the start (a new LLVM's objects may not link with wasi-sdk-12's LLD 11),
  while removing the fmaf helper (B5), switching CI to the emcc oracle and re-proving every wasm row are cycle 30, so wasm parity is re-proven
  once (D55). K=2 is safe because w2 only adds new files under `harness/` and uses the current master binary for its candidates. R24 NEW.
- D57 (operator, 2026-10-28): **the DevX test suite (`docs/PROPOSAL-DEVX-SUITE.md`) is ADOPTED and belongs to Phase 4 (Harden).**
  Do not schedule it before Phase 4 opens. In Phase 4, build suite v0 (runner, rubric, judge prompt, calibration set, and
  scenarios A01–A02, A07–A08, C01–C06, D01, D05), run it to produce the baseline report, then use that report to plan the
  clang-style CLI and diagnostics work (proposal §8). Later suite versions (v1 multi-file / integration, v2 runtime debugging
  plus the regression gate) follow as the features they test land. The operator's answers in proposal §10 bind: a separate
  DevX judge; held-out scenarios curated by the operator outside the repo; no CLI or diagnostics work before the baseline;
  embedded target B03 on hold until pdlang is a working baseline compiler.
- D58 (cycle 29, judge): **container + LLVM 23.1.4 / inkwell 0.11 port and the emcc wasm oracle ACCEPTED (merged master `e44432b`); cycle 30 = K=1
  `w1-wasm-reproof` (B6 part 2).** PART 0 fast-forwarded master to `session` (operator `8bad9ca`, `fcce79a` = D57); master had therefore diverged
  from `cycle29/integration` (base `8b9969b`), so the judge reconciled (merge master → integration `b889dd9`, `ci/run.sh full` EXIT 0 on it) before the
  ACCEPT merge. Judge re-proof used its OWN anchor extractor + sweep script (not the worker's), run inside the image: every native/ARM/wasm row
  in the worker's table reproduced exactly. Container reproducibility: a cached `ci/container.sh build` from the committed Dockerfile returns the
  same image ID; a COLD rebuild was NOT run by the judge (unknown — apt pins resolve against the live archive, BACKLOG B8). The judge's exp~
  probe shows the host's glibc 2.26 was the outlier, so R21 is expected to close against the emcc oracle. Cycle 30 is K=1 because putting emcc in
  the container, switching CI, removing the fmaf helper and re-proving wasm all touch `ci/Dockerfile` / `ci/run.sh` / the wasm refs and depend
  on each other. B4 resolved (native `.o` ref == CI's on this host; still not gated, host-cpu dependent). New BACKLOG B8 (apt snapshot), B9 (git
  in container from a linked worktree), B10 (linked wasm 14 KB → 107 KB debug sections). D3's LLVM-11 pin is SUPERSEDED (LLVM 23.1.4 in the container).
- D59 (operator, 2026-10-28): **PROGRESS.md keeps only the last cycle; older entries are archived verbatim.** At 332 KB / 4,479 lines,
  PROGRESS.md was too large for every role to read on every wake. After appending its ruling for cycle N, the judge runs
  `python3 loop_dispatch.py archive-progress <N-1>`, which moves every entry of cycles < N-1 verbatim and in order to
  `progress/PROGRESS-ARCHIVE.md` (append-only, judge-owned, tracked). It checks that no line is lost and does nothing on a rerun.
  The judge commits both files with its ruling on every verdict and must never move or summarise entries by hand. All roles read
  PROGRESS.md fully and grep the archive only for a specific past cycle. The first run (cycle 30 judge) moves cycles 0-28.
- D60 (cycle 30, judge): **B6 part 2 ACCEPTED (merged master `a644ed1`); B6 COMPLETE; milestone M2 cut.** PART 0 fast-forwarded master to
  `session` (operator `ce48389` = D59); master had therefore diverged from `cycle30/integration`, so the judge reconciled (merge master →
  integration `7bd875e`, `ci/run.sh full` EXIT 0 on it) before the ACCEPT merge. Judge re-proof with its OWN scripts inside `pdlang-ci:c30`
  (`harness/evidence/judge-probes-cycle30/`): 55 patches (47 anchors + j1–j5 + 3 fresh j6–j8) → native 110/110 inf, wasm 110/110 inf and 0
  differing samples vs the emcc oracle and vs native hvcc, emcc-hvcc == native-hvcc bit-for-bit 55/55, fma == hvcc on every target, 0 helper,
  0 fast-math, ARM 110/110 link; negative control −6.63 dB. Own 4,000,000-triple fmaf set: wasi-sdk 34 and emcc 0 mismatches vs glibc
  (naive-double control 374,401). Host `owlprogram:develop` vs in-container emcc renders cmp-identical on 2 fresh probes. Native bench
  0.1997 (unchanged). A COLD `--no-cache` rebuild of the committed Dockerfile succeeded and passed `ci/run.sh full` with identical refs (B8:
  reproducible today, still live-archive dependent). **The wasm oracle is now hvcc-on-emcc in CI; the wasm column of the matrix means that.** R21, R22, R24 CLOSED; BACKLOG
  B1/B2/B5/B6 → Done; new B11 (emsdk/emscripten digests are first-download), B12 (committed sweep tooling). The deletion of
  `Project/src/wasmfma.rs` and its 4 tests (133 → 129) is ACCEPTED: they tested code that no longer exists.
- D61 (cycle 30, judge): **cycle 31 = breadth, K=2: `w1-cfilt` ‖ `w2-delay-model`.** w1 adds `biquad~`, `cpole~`, `czero~`, `czero_rev~`
  (signal-only composites; owns `Project/`, the anchor/probe evidence). w2 owns ONLY new files (`docs/DESIGN-delay.md`, `harness/delay_model.py`,
  its evidence) and touches no `Project/` file, so the two are disjoint. Delay lines were not given straight to an engineer because hvcc implements
  them with control timers + a table (R25): a model-first cycle avoids a worker inventing a scheduler under time pressure. The ctx ABI rule for
  any future sr-dependent state: additive only (`pdlang_ctx_size()` keeps its meaning); the concrete shape is decided from w2's note.

- D62 (cycle 31, judge): **cycle 31 ACCEPTED (merged master `19ab6bf`).** `biquad~` (compile-time coefficients via cycle-22 `Signal::Biquad`,
  hvcc's f32 `* -1` flips), `cpole~`, `czero~`, `czero_rev~` (complex one-pole/zero composites, fma placement from the generated C) lowered for
  render + ctx on three targets; 30 signal objects. Judge re-proof with its OWN probes (`harness/evidence/judge-probes-cycle31/`): 18 patches →
  native 36/36 inf, wasm 36/36 inf with 0 differing vs the emcc oracle, fma == hvcc everywhere, 0 fast-math, ARM 36/36; 4 mutants < 90 dB;
  4 hard errors; anchors 564/564 byte-identical vs `a644ed1` (judge-built base binary in a temporary detached worktree, removed). The delay
  model is ACCEPTED as the specification for cycle 32: the judge re-ran it on the verbatim patch and 3 fresh probes (incl. a block size of 37
  and the measured `trunc(D)==size` → delay-0 quirk) with 0 differing vs native AND emcc hvcc. **ctx-ABI choice for sr-dependent state:
  Option A** (`docs/DESIGN-delay.md` §5): capacity fixed at compile time for a declared max sr; `pdlang_ctx_size()` keeps its signature and
  meaning (bytes for this compiled patch); additive `int32_t pdlang_ctx_max_sr(void)`. Defaults: 96000 Hz native/wasm, 48000 Hz thumbv7em (OWL
  runs at 48 kHz; OWL RAM budget unknown — recorded, not measured). `pdlang_init` with `sr > max` must never write out of bounds; its exact
  behaviour is the worker's to define, document in STATE-ABI and unit-test. Option B stays available later. Process note: the collector found an
  untracked copy of w2's fragment in the central worktree (a worker wrote outside its worktree once); harmless, recorded, the cycle-32 TASKS
  repeat the rule.
- D63 (cycle 31, judge): **cycle 32 = K=2: `w1-delay` ‖ `w2-sweep`.** w1 owns `Project/`, `docs/STATE-ABI.md` and its evidence; w2 owns only
  `harness/sweep.py`, `harness/corpus.txt`, its evidence, `ci/run.sh` and `ci/README.md` — disjoint (w1 may not touch `ci/`, w2 may not touch
  `Project/` or any existing `harness/*.py`). B12 is scheduled now because every judge since cycle 29 has re-written the same sweep, and R14 (CI
  gates one patch) has been open since cycle 21; a committed sweep is the prerequisite for gating more patches. The new tier is NOT put into
  `ci/run.sh full` this cycle — the cycle-32 judge decides from its runtime and stability.
- D64 (cycle 32, judge): **cycle 32 ACCEPTED (merged master `37be688`).** `delwrite~`/`delread~` (fixed delay) lowered: static ring buffer,
  hvcc's f32 init chain, the `trunc(D)==size` quirk, read-before-write only for a reader in its writer's input chain; Option A ctx ABI
  (`--max-sample-rate` internal emit option, defaults 96000 native/wasm and 48000 thumbv7em; `pdlang_ctx_max_sr()` only on delay modules; size and
  head clamped in float before the int cast, so `sr > max`, NaN, ±inf, 0 and negatives stay in bounds — judge ASan, 11 values). Unverified
  shapes (`delread~ 0`, cascades, delay + `s~`/`r~`) are hard errors → BACKLOG B15. Committed sweep (B12) ACCEPTED as the judge's re-proof tool:
  the judge ran it on the merged tree and used `--compare-bin` (876/876 vs `3d41ebb`); its fixed 48000/480/100 geometry needed a judge wrapper
  (`judge-probes-cycle32/geo32.py`) → geometry option in cycle 33. Judge re-proof with OWN probes: 5 fresh delay patches + verbatim × 4
  geometries 24/24 inf / 0 differing (wasm vs emcc), ±1-sample mutants 18.66 / 15.25 dB, 7 hard errors. R25 CLOSED; NEW R26; BACKLOG
  B15–B17 parked, B14 scheduled, B12 done.
- D65 (cycle 32, judge): **cycle 33 = K=3: `w1-vd` ‖ `w2-sweep2` ‖ `w3-ctlmodel`.** w1 owns `Project/`, `docs/STATE-ABI.md` and its evidence;
  w2 owns `harness/sweep.py`, `harness/corpus.txt`, the two wasm shims (geometry `#ifndef` only), `ci/run.sh`, `ci/README.md` and its evidence;
  w3 owns only new files (`docs/DESIGN-control.md`, `harness/control_model.py`, its evidence). Disjoint; none needs another's output within the
  cycle (w2's corpus gets cycle-32 probes, not w1's new ones). The sweep goes INTO `full` (quick form) because every judge and collector now runs
  it anyway and R14 has been open since cycle 21; the ≤ ~180 s condition keeps engineer gates usable with three workers on one host. B3 waits one
  cycle because w1 owns `slice0.rs`. Control-layer IMPLEMENTATION waits for w3's model (D61/D62 precedent).
- D66 (cycle 33, judge): **cycle 33 ACCEPTED (merged master `7d5979d`; reconciled with the operator's `75cc7f4`, `loop_dispatch.py` only).**
  `vd~`/`delread4~` lowered (hvcc `vd~.pd` op for op, mirror slot, remote head); verbatim `test-vd.pd` (bare zero `table`) supported as silence;
  unverified orders hard-error (→ BACKLOG B18). Sweep `--geom`/`--ctx-partition` and the GATED quick sweep in `full` accepted → R14 CLOSED. Control
  model + DESIGN-control accepted as the spec for the control lowering (R26 de-risked). Judge re-proof with OWN probes: 5 fresh vd~ patches × 4
  geometries + w1's 10 at 96000/64 → 40/40 inf, +1-sample mutant 29.07 dB, 5 hard errors, `--compare-bin` 1032/1032; control model on 2 fresh probes +
  verbatim × 3 geometries 12/12 0 differing. NEW R27 (signed zero at dac~, pre-existing) found by the judge's j22.
- D67 (cycle 33, judge): **cycle 34 = K=2: `w1-outfix` ‖ `w2-corpus`; the `line~` lowering moves to cycle 35.** R27's fix and B3 both change every
  render ref; landing them together BEFORE the control lowering keeps one re-baseline and lets cycle 35 demand "every pre-existing anchor
  byte-identical" + "0 differing" (DESIGN-control §7's DoD) on clean refs — `line~` outputs exact zeros and ramps through zero, so R27 would bite it.
  w1 owns `Project/` + the committed render refs + its evidence; w2 owns `harness/corpus.txt`, `harness/sweep.py`, a new negative-corpus file, `ci/run.sh`,
  `ci/README.md` and its evidence — disjoint; w2's rows pass the SNR bar before and after w1's fix.
- D68 (cycle 34, judge): **cycle 34 ACCEPTED (merged to master; no reconcile — master had not moved).** `dac~` accumulation (R27) and the
  render-loop alloca hoist (B3/R23) landed with ONE re-baseline of the committed render refs; the ref `.ll` diff (read by the judge) holds only the
  alloca moves and `fadd s, +0.0`, which survives in native/wasm/ARM objects. Judge re-proof with OWN probes: k1/k2 (3-edge fan-in, ±1e8
  cancellation, two connect orders), k3 (unconnected left channel, right −0.0), k5 (two-signal `*~` by zero) × 4 geometries → 16/16 inf / 0
  differing, base 1473–27861 differing on k3/k5; bs-1 20000-block wasm renders run (base trap); own alloca scan 0/2695. w2's corpus (111 rows),
  `sweep-neg` and `model` tiers accepted; `model` stays out of `full` (~68 s > ~30 s budget). Bench +14.5 % recorded (D19) → BACKLOG B22. R23 and
  R27 CLOSED. Process note: w1 left an untracked byte-identical copy of its fragment in the central worktree (2nd time in 3 cycles, after w2 in
  cycle 32); the collector moved it aside. Cycle-35 TASKS repeat the rule with the exact path to write.
- D69 (cycle 34, judge): **cycle 35 = K=2: `w1-line` ‖ `w2-sweepfix`.** w1 owns `Project/`, `docs/STATE-ABI.md`, `docs/DESIGN-control.md` and its
  evidence; w2 owns `harness/sweep.py`, `harness/corpus.txt`, `harness/corpus-negative.txt`, `ci/run.sh`, `ci/README.md` and its evidence —
  disjoint, and w2's new corpus rows are pre-existing objects only (no control patch enters the corpus before w1 is accepted; cycle 36 adds them).
  The control lowering is the next charter step (R26 de-risked, refs now clean); the sweep fixes are independent G5 debt (B21 is a false FAIL on a
  valid patch; hard errors are still checked by hand every cycle).
- D70 (cycle 35, judge): **cycle 35 ACCEPTED (merged master `73ceacd`).** The collector's merged `full` was RED on ONE `sweep-err` row: w1-line's
  control front end now refuses `herr33_h3_msg` (msg → vd~) first, with a new message; the refusal (rc 15 × 6 emits) held, w2's REGEX pinned the old
  text. The judge updated that one REGEX (`0e9d5a0`, on top of the integration tip, detached; recorded) and re-ran `full` on that tree: EXIT 0.
  Accepted: the static loadbang schedule (`control.rs`) + `line~` + `phasor~` inlets (w1), B21 + `expect=error` + `sweep-err` (gated in `full`, 0.1 s)
  + 10 cycle-34 probes into the corpus (w2). Judge re-proof with OWN probes: q1–q4 × 4 geometries 16/16 inf / 0 differing; verbatim ×3 + q3/q4 at
  22050/100 and 88200/128 bit-exact vs both oracles and the model; `--compare-bin` 1332/1332 vs `8d101ff`; fresh hard error (`f` into `line~`).
  Not re-run: w1's two compiler mutants. Coupling lesson → BACKLOG B26 (no rewording of existing diagnostics without saying so). B21 DONE; NEW B24
  (dac~ args ignored, scheduled), B25 (phasor~ freq message refused where hvcc ignores).
- D71 (cycle 35, judge): **cycle 36 = K=2: `w1-dacargs` ‖ `w2-ctlcorpus`.** w1 owns `Project/`, `docs/STATE-ABI.md`, `docs/DESIGN-control.md` and its
  evidence; w2 owns `harness/sweep.py`, `harness/test_sweep.py`, the three corpus files, `ci/run.sh`, `ci/README.md` and its evidence — disjoint. w2's new
  rows run on the cycle-35 compiler; w1 must keep them byte-identical (its `--compare-bin` covers the cycle-35 control evidence corpora too) and must
  not reword an existing diagnostic (B26), so w2's REGEXes stay valid after the merge. B24 is a silent G1 defect (wrong channel, no error), so it goes
  first; `sig~`/`osc~` messages are the next most common static-control shapes in real patches.
- D72 (cycle 36, judge): **cycle 36 ACCEPTED (merged master `ec64e95`; no reconcile, no judge fix — master had not moved and the merged `full`
  was green).** `dac~` channel args per hvcc `HLangDac.reduce()` (B24 DONE; > 2 channels refused → B28) and `sig~` value / `osc~` freq + phase
  messages in the static schedule (w1); `sweep.py` mono layout, verbatim control tests + p1–p7 + q1–q4 gated (140 rows), 19 refusals into
  `sweep-err` (31), 3 control negative rows, gated leg at `--jobs 8` on ≥ 16 cores (127 s) (w2). B26's rule held: no existing diagnostic moved,
  `sweep-err` 31/31 on the merged tree. Judge re-proof with OWN probes: r1–r6 × 4 geometries 24/24 inf / 0 differing; r6 on the base −3.01 dB;
  `--compare-bin` 1500/1500 + 168/168 vs `524b1c7`; 3 fresh refusals. Not re-run: w1's two mutants. w1's f1 finding reproduced (90.85 dB,
  47 723 differing) → B27.
- D73 (cycle 36, judge): **cycle 37 = K=2: `w1-argexact` ‖ `w2-gate36`.** B27 is a silent G1 bit-exactness gap in pdlang's own code on any patch
  with a fractional arg (the common case in real patches), and it passes the > 90 dB bar, so only an object-by-object reading of hvcc's C finds the
  rest — it goes before more breadth. w2 gates what cycle 36 proved by hand and adds a non-gating inexact report (C1 keeps the SNR bar; the report
  only makes a bit-exactness slip visible to the judge). Disjoint: w1 owns `Project/`, a new `docs/DESIGN-args.md` and its evidence; w2 owns
  `harness/sweep.py`, `harness/test_sweep.py`, the 3 corpus files, `ci/run.sh`, `ci/README.md` and its evidence. Neither lifts an existing refusal
  (each has a gated row) and w1 rewords no diagnostic (B26), so w2's REGEXes stay valid after the merge. `metro` / value objects wait for a cycle
  in which ONE worker owns both `Project/` and `corpus-errors.txt` (lifting a refusal must update its row in the same branch).
- D74 (cycle 37, judge): **cycle 37 ACCEPTED (merged master `dbd2bd0`; master had moved by operator `84ab318` (`loop_dispatch.py` only), so the
  judge reconciled first: detached merge `7307458`, `full` EXIT 0 on it, then `git merge --no-ff cycle37/integration` — same tree; no judge fix).**
  B27 DONE: creation args / message floats as hvcc's C float literal at every site (`docs/DESIGN-args.md`); the cycle-36 probes + f1 + judge r1–r6
  gated (165 rows), 15 refusals into `sweep-err` (46), 2 negative rows, non-gating `inexact=N` report (w2). Judge re-proof with OWN probes: t1–t4 ×
  4 geometries 16/16 inf / 0 differing; base build 4 bar FAILs + 11 inexact; `--compare-bin` 9 moved corpus patches, all non-f32-exact osc~ freq,
  all exact after. Not re-run: w1's 60-row probe sweep, w2's default-N sweep. NEW B29 (out-of-range / non-finite args unprobed).
- D75 (cycle 37, judge): **cycle 38 = K=2: `w1-sigbr` ‖ `w2-ctlvec`.** The signal surface still lacks objects that need no control layer
  (`throw~`/`catch~`, `samphold~`, the `mtof~` unop family) — cheap, proven-recipe breadth (G1) for one `Project/` owner, who also owns the three corpus
  files so its new rows and refusals are gated in its own branch (D73's rule). The charter's G1 also names hvcc's CONTROL vectors (111
  `tests/pd/control` patches with golden print traces) and pdlang has no `print` and no runtime messages; following the cycle-31/33 recipe (model
  before lowering), w2 builds the oracle runner + inventory + design first, touching no `Project/`. Disjoint: w1 owns `Project/`, `docs/STATE-ABI.md`,
  `harness/corpus*.txt` and its evidence; w2 owns new `harness/control_vectors.py` + `harness/test_control_vectors.py`, new
  `docs/DESIGN-control-runtime.md`, `ci/run.sh` + `ci/README.md` (a non-gating `ctlvec` tier) and its evidence.
- D76 (cycle 38, judge): **cycle 38 ACCEPTED (merged master `b05a1fb`; master had not moved since `0890c8e`, so no reconcile; no judge fix).**
  w1: `throw~`/`catch~` (≥ 2 throws = `ReadKind::Mix`, hvcc's `__add~f` cascade + per-throw file-order delay), `samphold~`, `mtof~`/`dbtopow~`/
  `dbtorms~` lowered; `ftom~`/`powtodb~`/`rmstodb~` refused (`__log2~f`, B33); 19 probes gated (190 rows), 12 refusals (58), 2 negative rows (14).
  w2: `harness/control_vectors.py` + `ci/run.sh ctlvec` (non-gating) + inventory + `docs/DESIGN-control-runtime.md`. Judge re-proof with OWN probes
  k1–k5 × 4 geometries: 20/20 bit-exact; k4 @ 48000/480/100 byte-identical to hvcc incl. 10 421 `+inf` samples but scored −inf by `sweep.py` (NEW
  B30, not gated yet); `--compare-bin` vs base identical on 7 corpora; ctlvec table reproduced. NEW B30, B31 (w1), B32 (w2), B33.
- D77 (cycle 38, judge): **cycle 39 = K=2: `w1-print` ‖ `w2-sweepfix`.** The charter's G1 names hvcc's control vectors and pdlang passes none;
  w2's design shows the 4 simplest are loadbang-only and need only `print` + compile-time atoms on the cycle-35 static schedule — the smallest
  step that turns the control half of G1 from 0 into a number. One `Project/` owner who ALSO owns `harness/corpus-errors.txt` (it lifts
  `herr35_h03_print`, B26/D73) and the control runner + `ci/` (its new gated step). In parallel, `harness/sweep.py` gets two exactness fixes the cycle
  exposed (B30 non-finite identical renders, B31 dead-chain fma rule) plus the B29 characterisation that B30 unblocks — disjoint files (w2 owns only
  `harness/sweep.py`, `harness/test_sweep.py`, its evidence + fragment), and w1 needs no sweep change (its print patches are judged by the control
  runner, not by SNR). k4 is gated next cycle, after B30 merges.
- D78 (cycle 39, judge): **cycle 39 ACCEPTED (merged master `5ae2ecd`; master had not moved since `ee50b6a`, so no reconcile; no judge fix).**
  w1: `print` as the `pdlang_host_print` import from `pdlang_init` (declared only where used), compile-time bang/f32/symbol atoms, bare `t`, `t a`,
  the `, f N` suffix; 4 verbatim control vectors line-exact vs golden + hvcc NONE on native + wasm, ARM link; `ctlvec-pdlang` gated in `full`
  (3 probes + 1 negative); `herr35_h03_print` lifted, 5 new herr39 rows (62); judge k1/k2/k3/k5 gated (194 rows). w2: `sweep.py` B30 + B31, B29
  characterised (31 probes). Judge re-proof: `full` EXIT 0; FRESH j1/j2 control probes MATCH 7/7 columns; j3/j4 refused; k4 + NEW NaN probe m1 × 4
  geometries 8/8 ok; `--compare-bin` vs base 2028/2028 + 7 corpora identical. **B31 policy ruled: the range `live <= pdlang <= all` is ACCEPTED**
  (a dead chain cannot change a sample; the render columns still check every sample). w2's branch history carries 3 hvcc core dumps (~1.6 MB,
  removed in the tree); no history rewrite (C5). NEW B34 (inf/nan text), B35 (`--help` as output path), B36 (signal shims lack the print hook).
- D79 (cycle 39, judge): **cycle 40 = K=2: `w1-ctlbinop` ‖ `w2-shimlog2`.** With `print` landed, the next cheapest control vectors (DESIGN §4
  targets 5 + 9) need control fan-out order and the four arithmetic binops on the static schedule — one `Project/` owner who also owns the corpora
  (lifting the fan-out refusal must update its rows in the same branch, D73/B26) and the control runner + `ci/` (its new vectors join
  `ctlvec-pdlang`); it also takes B34 (a refusal in `Project/` + its `expect=error` rows) and gates the judge's k4/m1/j1/j2. In parallel, two
  harness/doc-only enablers on disjoint files: B36 (the print hook in the signal shims, which w1 does not need this cycle — its print patches are
  judged by the control runner) and B33's characterisation (no `Project/`), so a later signal cycle can lower `ftom~`/`powtodb~`/`rmstodb~` from a
  quoted recipe.
- D80 (cycle 40, judge): **cycle 40 ACCEPTED (merged master `ad87ad3`; master had not moved since `a1c2574`, so no reconcile; no judge fix).**
  w1: control fan-out in `#X connect` FILE order, depth-first (quoted); `+ - * /` + `div` as `HvControlBinop.c` (stateful vs `_k`, lists, bang /
  symbol ignored — w1's finding that hvcc does NOT re-output on bang is correct and overrides the TASKS 40.1 wording; `/ 0` → 0; `div` truncates;
  UB / NaN refused); dac~-less control-only patches silent stereo; B34; 7 new verbatim control vectors (11 total) + f1–f4 + j1/j2 + n2 gated;
  `herr35_h08_fanout` replaced by herr40_e01–e05 (72 rows); k4/m1/s1/s2/s3 gated (199 rows). w2: B36 weak print hook in the 4 signal shims (wasm
  guarded by `-DPDLANG_PRINT_HOOK`: unguarded it grew the linked `.wasm` 109 820 → 150 816 bytes), B33 `docs/DESIGN-log2.md`. Judge re-proof:
  `full` EXIT 0; FRESH j5/j6 MATCH 7/7 columns; k6 × 4 geometries 4/4 inf; `--compare-bin` vs base 2064/2064 + 8 corpora identical. NEW B37
  (a self-connected control binop crashes hvcc; pdlang accepts it).
- D81 (cycle 40, judge): **cycle 41 = K=2: `w1-log2` ‖ `w2-ctlmsg`.** B33's recipe is now quoted and its libm risk measured zero on native/wasm, so
  the 3 refused `mtof~`-family objects are the cheapest signal breadth left (G1) — one owner of `slice0.rs` who also owns the 3 corpus files (it lifts
  the herr38 rows, B26/D73) and gates the print + signal probes B36 unblocked. The control half's next loadbang-only targets (DESIGN-control-runtime
  §4 rows 8 + 10: `,` / `;` messages, internal `s`/`r`) live in `control.rs` / `pdparse.rs` — a second `Project/` owner on DISJOINT files. The corpus-errors
  coupling is broken by scope, not by sharing: w2 lifts no existing refusal row (the `,` refusal stays for `del`-dispatched / signal-target messages,
  `r` with no internal sender stays host input) and puts its new refusals in its own evidence corpus, which the judge folds into
  `harness/corpus-errors.txt` next cycle. If either worker finds it needs a file the other owns, it STOPS that part and reports.
- D82 (operator, 2026-10-28): **Operator changes arrive on per-change `user-session-<id>` branches; the single `session` branch is retired.
  The crate directory `src/` is renamed `Project/` (so the code is `Project/src/*.rs`, not `src/src/*.rs`).** Supersedes D32's branch model.
  (1) Each user-prompted change is committed on a new branch `user-session-<id>` (`<id>` = a login or other short identifier, e.g.
  `user-session-user-1029a`), created off master, usually in its own worktree `../pdlang-worktrees/user-session-<id>`. (2) Judge PART 0
  classifies every `user-session-*` branch BEFORE merging anything: branches already an ancestor of master are removed (`git worktree remove`,
  then `git branch -d`; never forced); the rest are merged into master. A branch is NEVER merged and removed in the same wake: one merged in
  this wake is removed by a later wake. A branch with no commits of its own yet (reflog has only its creation) is skipped: the operator is still
  working on it. (3) The PART-1 step that rebased `session` onto the new master is deleted. The `session` branch and worktree were removed.
  (4) Rename: every live reference (ci/run.sh, harness/bench.sh, harness/sweep.py, docs, tasks, README, the dispatcher) now says `Project/`.
  Verbatim history (PROGRESS.md, PROGRESS-ARCHIVE.md, progress/fragments/, harness/evidence/) is left as recorded: there `src/src/X` means
  today's `Project/src/X`. **Cycle-41 handover:** both cycle-41 worker branches predate the rename and only MODIFY existing `src/src/*` files, so
  git's rename detection carries their edits to `Project/src/*` when you reconcile master into `cycle41/integration` (D21). FANOUT.json /
  TASKS.md owns_files for cycle 41 read `src/src/X` = `Project/src/X` for the ownership check. After the reconcile, grep the merged tree for
  stale `src/src` / `"$ROOT/src"` references the workers added (about 6, e.g. in `docs/DESIGN-log2.md` line 3 and their fragments) and fix
  them in live files; re-run `ci/run.sh full` on the reconciled tree as D21 already requires.
- D83 (cycle 41, judge): **cycle 41 ACCEPTED; reconciled across D82.** w1: `__log2~f` (DESIGN-log2 §3) + `ftom~` / `powtodb~` / `rmstodb~`,
  herr38 e03–e05 replaced by herr41 e01–e03 (NEW diagnostics; hvcc accepts e01/e03 — honest "not verified" limits), probes l1–l8 + q1–q4/p3/k6
  gated (219 rows). w2: `,` sequencing, `;` remote sends, internal `s`/`r` buses (hvcc `group_control_receivers` order), control `pd`
  sub-patches, B37; 4 verbatim control vectors + c1–c5 + j5/j6 + n3 gated. Judge: master (`e30d11c` + `03f9891`) merged INTO integration first
  (`44fe799`, rename detection carried every edit, blobs identical), 2 stale `src/src` refs fixed, w2's 8 error rows folded into
  `harness/corpus-errors.txt` and its 3 bus→sig rows into `harness/corpus.txt` (as D81 planned), `full` re-run on the reconciled tree EXIT 0
  (222/222, 80/80, ctlvec 34 bad=0); FRESH j7/j8 MATCH 7/7, j41s 4/4 inf; compare-bin 2160/2160. NEW B38 (signal-rate `osc~` freq refused), B39
  (`;` into a signal object / del-dispatch sends refused). Honesty: the judge's first j7 golden mispredicted the leading-`\;` quirk; it was
  re-derived from hvcc's source before any control-vector run (RESULTS §2).
- D84 (cycle 41, judge): **cycle 42 = K=2: `w1-ctlmath` ‖ `w2-oscsig`.** G1's definition is hvcc's own `tests/pd/**` vectors; ~27 of the
  remaining control vectors need only ControlBinop/ControlUnop ops folded at the loadbang instant — one mechanism (`binop_eval` + a new
  `unop_eval`) in `control.rs` (+ `pdparse.rs` for object spellings: `==`, `!=`, `&&`, `<<`, `%`, `bng`, a bare-float object `N` = `f N` only if
  a target test needs it), the cheapest breadth left; the minimum bar is 12 vectors MATCH, the rest reported with reasons. Compile-time folding
  evaluates libm on the HOST: per the operator's core-library rule, any %g mismatch from a 1-ulp libm difference is characterised and
  backlogged, never hand-worked-around. The signal half takes B38 — a signal-rate `osc~` frequency (FM, `mtof~` → `osc~`) is common in the
  OwlProgram target set and lives only in `slice0.rs` — with the 3 corpus files (it lifts `herr36_e07`, B26; ≤ 10 new corpus rows so the quick
  sweep stays under ~220 s, B20). Disjoint files; w1 adds NO `corpus-errors.txt` row (its refusals go in its own evidence corpus, folded by the
  next judge, as in D81). If either worker needs a file the other owns, it STOPS that part and reports.
- D85 (cycle 42, judge): **cycle 42 ACCEPTED; reconciled across four operator branches.** PART 0 merged `user-session-user-backlog`, `-ir`
  (fast-forwards), `-matrix`, `-n1` into master (none removed: all four were unmerged at classification; a later wake removes them). Master was then
  merged INTO `cycle42/integration` (`8d82e3c`, no conflict) and `full` re-run there: EXIT 0 (215 tests, 239/239 in 161.7 s at N=1, sweep-err
  80/80, ctlvec 68 bad=0). First wake under N=1: the stability sweep (`--n 4 --emcc-n 2`) gave hvcc intra-cluster inf on 239/239 rows (native and
  emcc), so N=1 is safe on this corpus. w1: 27 verbatim control vectors (42 total), `bang`, bare-number objects, the no-arg `k = 0` fix; 13 refusal
  rows folded into `harness/corpus-errors.txt` (93). w2: B38 `Signal::OscSig`; o1–o7 gated; `herr36_e07/e08` → `herr42_e01/e02`. Judge FRESH j9
  MATCH 7/7, j42s 4/4 inf (folded, +4 rows); compare-bin vs `080449d` 2292/0. Process finding: w2 committed two stray ELF files (`--help`, `-o`) at
  the repo root (removed `211d40e`) — B35/B-OP2 reproduced, which makes B-OP2 urgent. NEW B40 (Nyquist `(int)` UB), B41 (`fmaxf` signed zero),
  B42 (pdlang stricter than hvcc on two `osc~` shapes). COMPLIANCE-MATRIX follows the operator's new protocol (status values only).
- D86 (cycle 42, judge): **cycle 43 = K=2: `w1-mainclean` ‖ `w2-ctlvalue`.** B-OP2's own trigger ("a worker trips over the dead paths") fired in
  cycle 42, so it is scheduled ahead of more signal breadth; it lives in `main.rs` / `lib.rs` / `slice0.rs` (dead `build_slice0_module`) plus the
  ref cmps in `ci/run.sh` and `harness/bench.sh`. The control half's next loadbang-only group — value, routing and conversion objects, ~22 vectors —
  lives in `control.rs` / `pdparse.rs` + the control runner. The only shared file would be `ci/run.sh` (w1's ref cmps vs w2's probe list), so w2 does
  NOT edit it: upstream vectors are gated via `PDLANG_SUPPORTED` (w2's file) and w2's probes + judge j9 go in a probe list the next judge folds
  into `ctlvec-pdlang` (as D81/D84 did for refusal corpora). If either worker needs a file the other owns, it STOPS that part and reports.
- D87 (cycle 43, judge): **cycle 43 ACCEPTED; master was the integration base (no reconcile).** PART 0 removed the four `user-session-*` branches
  merged in cycle 42 (worktrees removed, `git branch -d`). `full` EXIT 0 on `01db010` (224 tests, `cli_hygiene` PASS, refs IDENTICAL, 243/243 in
  165.2 s, sweep-err 93/93, ctlvec 86 bad=0). w1 (B-OP2 + B35): the five fixed-output commands and their only-reachable library code deleted; refs
  and bench on `render-emit-mul* test-osc.pd`; the judge checked the re-baseline itself — wasm `.o`/`.wasm` identical, wasm/arm `.ll` module name
  only, native `.ll` = datalayout + two br-only latch blocks folded (IR printed after emission), native AND arm `.text` byte-identical. B-OP2 and
  B35 DONE. w2 (B19 step 5): 18 more verbatim vectors (60 of 108); 13 refusal rows folded (sweep-err 106); w2's probes + judge j9 + FRESH judge
  j10 folded into `ctlvec-pdlang` (93 rows bad=0). compare-bin vs `4503620` 2388/0 + 558/0 + 336/0. Stability sweep not required (no hvcc-side
  change). Stale `render-emit-arm` / `pdlang_scale.o` doc references fixed by the judge; `pdparse.rs` comment refs left to its next owner.
- D88 (cycle 43, judge): **cycle 44 = K=2: `w1-ctllist` ‖ `w2-timedmodel`.** The control half's remaining 48 vectors split into (i) loadbang-only
  breadth that the static schedule can still fold — the `list` family (8 vectors) + maybe `pack_symbol` / `until` — and (ii) TIMED output (`del`
  dispatch, `pipe`, `metro`, `timer`, control `line`, `loadbang` timing; 6 vectors) that the static schedule cannot express yet, plus abstractions
  / `declare` / `$0` (B-OP3), tables and GUI. (i) is the next cheap breadth in `control.rs`. (ii) is a new mechanism, so — as D75 did for the
  first control work — it starts as a MODEL proven line-exact against hvcc before any lowering, owned entirely in `harness/` + `ci/` + a new
  design doc; the lowering follows in cycle 45 with the model as its spec. Disjoint files: w1 owns `control.rs` / `pdparse.rs` / the control
  runner (`control_vectors.py`, its test) / DESIGN-control-runtime; w2 owns `control_model.py` (+ new model files) / `ci/run.sh` / `ci/README.md`
  / the new DESIGN-control-timed. w1's probes and refusal rows go in its evidence dir for the next judge to fold. If either needs the other's
  file, it STOPS that part and reports.
- D89 (cycle 44, judge): **cycle 44 ACCEPTED; master was the integration base (no reconcile); PART 0 no-op.** `full` EXIT 0 on `2e26ce4` (234
  tests, refs IDENTICAL, 243/243 in 164.9 s, sweep-err 106/106, ctlvec 102 bad=0). w1 (B19 step 6): `__list` op for op from `cList_onMessage`,
  `pack` `s` slots, `until` transcribed from `libs/pd/until.pd` — 9 more verbatim vectors (69 of 108); test_list_store2 left (del dispatch, `$0`,
  `send`); 14 refusal rows folded (sweep-err 120/120), incl. the measured hvcc `list store` use-after-free (B43, an upstream report candidate).
  w2 (B19 step 7, model first): `harness/control_timed_model.py` line-exact vs golden + hvcc native + emcc on all 6 timed vectors + 4 probes,
  6 mutants; DESIGN-control-timed (static init-time table for the finite class, ctx queue of 8·D+1 nodes for self-rearming delays). Judge FRESH j11
  (list) MATCH 7/7 and j12 (timed) EXACT, both first run, both folded (ctlvec 109 rows bad=0; timed leg 12 rows). compare-bin vs `b5ad215` 2388/0 +
  636/0 + 336/0. Stability sweep not required. Process: two workers shared one runtime scratch and collided in `ci/run.sh`'s default dirs (B44, R19)
  — per-worker scratch made a TASKS rule.
- D90 (cycle 44, judge): **cycle 45 = K=2: `w1-ctltimed` ‖ `w2-parser`.** D88's plan holds: the timed model is the spec, so the lowering starts
  with its cheap, exact half — the finite (static) class, an init-time event table delivered by `pdlang_process` (DESIGN-control-timed §6 step 1) —
  and leaves the self-rearming class (`metro`, control `line`) to a ctx queue in cycle 46. That work lives in `control.rs` / `slice0.rs` /
  `pdparse.rs` + the control runner + the print shim + STATE-ABI + `corpus-errors.txt` (to retire `herr39_e01` / `herr40_e01` where lowered). Of
  the 39 vectors still unsupported, the largest group now needs abstractions / `declare` / `$N` / `$0` / sub-patches — B-OP3's own trigger — so
  the parser DESIGN and a standalone tokenizer prototype run beside it in files nobody else touches (`docs/DESIGN-parser.md`, a NEW
  `Project/src/pdlex.rs` + one `pub mod` line in `lib.rs`, its evidence dir); it is not wired into any emit path this cycle, and the front-end
  switch is a later, separately proven step (B-OP3: no sweep row may lose its parity result). Both workers' probe lists / refusal rows go in
  their evidence dirs for the judge to fold (nobody owns `ci/run.sh`). Each worker runs under its own `KIROCREW_SCRATCH/<id>` (B44).
- D91 (cycle 45, judge): **cycle 45 ACCEPTED; master was the integration base (no reconcile); PART 0 no-op.** `full` EXIT 0 on `8f78130` (266
  tests, refs IDENTICAL, 243/243 in 165.6 s, sweep-err 126/126, ctlvec 112 bad=0). w1 (B19 step 8): the static timed class lowered — a TIMED
  path in `ControlPlan::build` (symbolic-ts queue simulation, sr decision tree) after the unchanged static path, event table in ctx 4m–4q built by
  `pdlang_init` for the run-time sr and delivered by `pdlang_process`; test_delay / test_pipe / test_timer (72 of 108); 7 refusal rows retired as
  MATCHING probes, 13 NEW refusals (`metro` / control `line` / self-rearming `del` → run-time-queue diagnostic; 9 pending, ts bound, timer
  into a binop, …). w2 (B-OP3 S1): DESIGN-parser + `pdlex` (21 unit tests, wired into nothing), pdparse defects D1–D3 → BACKLOG B45 / B46.
  Judge FRESH j13 / j14 (float into `del`'s left inlet, `del 0` FIFO, `pipe` list + right-inlet change, `pipe flush` slot order, slot reuse,
  `timer`, a past-horizon event): model = golden = hvcc native = emcc and pdlang MATCH 7/7 + ARM, all first run; folded (ctlvec 133 rows bad=0,
  timed model 14 rows). compare-bin vs `b26ac91` 2388/0, errors(base) 678/0 + exactly the 7 retired rows, negative 336/0. Stability sweep not
  required (no hvcc pin / container / `sweep.py` change). Not reproduced: w2's differential (manifest holds absolute worker paths, B47).
- D92 (cycle 45, judge): **cycle 46 = K=2: `w1-ctlqueue` ‖ `w2-parsetree`.** D90's plan holds: the static class is lowered, so step 2 of
  DESIGN-control-timed §6 — the ctx queue for self-rearming delays — is next, in the same files (`control.rs` / `slice0.rs` / the control runner
  / the print shim / STATE-ABI / DESIGN-control-runtime / `corpus-errors.txt`), with test_metro / test_line / t2 / j12 as targets and a
  long-render row against hvcc as the capacity / drift proof. The parser proceeds by DESIGN-parser §4: S2 (a tree parser + a `Compat::Pdparse`
  adapter, struct-equal to `parse_patch` on every inventory file, not wired in) in files nobody else touches (NEW `Project/src/pdtree.rs`,
  `pdlex.rs`, one `pub mod` line in `lib.rs`, DESIGN-parser, its evidence dir). `pdparse.rs` is FROZEN for both (w2 reproduces it; D1–D3 are
  fixed in S4/S5, B45 / B46). B47 (portable driver) rides with S2. Probe lists / refusal rows / driver run lines go in evidence dirs for the
  judge to fold (nobody owns `ci/run.sh`). Each worker under its own `KIROCREW_SCRATCH/<id>` (B44).
- D93 (cycle 46, judge): **cycle 46 ACCEPTED; master was the integration base (no reconcile); PART 0 no-op.** `full` EXIT 0 on `a665eae` (284
  tests, refs IDENTICAL, 243/243 in 165.4 s, sweep-err 128/128, ctlvec 135 bad=0). w1 (B19 step 9): the run-time ctx queue — `libs/pd`
  `metro` / `line` / `delay` / `pipe` / `timer` / `samplerate~` expanded verbatim, run-time f32 values, `q_state` (STATE-ABI 4r), per-sample
  (ts, seq) head dispatch from `pdlang_process`, capacity 8·D+1+F proven at compile time; test_metro / test_line (74 of 108); 7 refusal rows retired
  as MATCHING probes, 9 NEW refusals (hvcc accepts all; the metro-fed `pipe` → B48; untested edges → B49); long renders vs hvcc native + emcc.
  w2 (B-OP3 S2): `pdtree.rs` + `to_patch(Compat::Pdparse)` wired into nothing, portable driver (B47 DONE). Judge FRESH j15 (golden first) MATCH
  7/7 + model EXACT first run, the del/tick tie discriminates `lifo`; j16 (control `line` retarget) long-render MATCH, no golden. compare-bin vs
  `9d7dee2` 2388/0 + 714/0 + the 7 retired rows + 336/0. Folds: w1's 16 probe rows + j15 / j16 → ctlvec-pdlang 154 rows bad=0; j15 → timed model
  15 rows; `pdtree_corpus` → `quick`. Stability sweep not required (no hvcc pin / container / hvcc-build change). COMPLIANCE: `del` / `metro` /
  NEW control `line` → subset (run-time messages), 63 control objects.
- D94 (cycle 46, judge): **cycle 47 = K=2: `w1-parsefront` ‖ `w2-ctlmisc`.** Of the 34 vectors left, 10 need abstractions / `declare` / `$N` /
  sub-patches (DESIGN-parser S4–S6), 8 tables / arrays, 3 GUI atoms, 2 signal↔control (`snapshot~`, `threshold~`); the rest (7 run vectors +
  5 expect-error / -warning) need only control objects. The parser path is the larger unlock, and S3 is now cheap and safe: the only production
  parse is `main.rs`'s `pdparse::parse_patch` call, and S2 proved `to_patch(Compat::Pdparse) == parse_patch` on every reachable file. So w1 does
  S3 (switch, compare-bin 0) then S4 (D1 / D2 fixed under `Compat::Hvcc`, predicted set, cross-checked against pd2hv) in `main.rs` / `lib.rs` /
  `pdtree.rs` / `pdlex.rs` / `pdparse.rs` / DESIGN-parser; w2 does the misc control vectors in `control.rs` / `slice0.rs` / the control runner /
  shim / STATE-ABI / DESIGN-control-runtime / `corpus-errors.txt`. Disjoint files; w2's probes avoid `#X declare` / `#X f` / escaped spaces so the
  S4 change cannot move them at merge. Probe lists / refusal rows go in evidence dirs for the judge to fold. Each worker under its own
  `KIROCREW_SCRATCH/<id>` (B44).
- D95 (cycle 47, judge): **cycle 47 ACCEPTED; master was the integration base (no reconcile); PART 0 no-op.** `full` EXIT 0 on `1a1b36e` (300
  tests, refs IDENTICAL, 243/243 in 168.2 s, sweep-err 136/136, ctlvec 164 bad=0). w1 (B-OP3 S3 + S4): the binary parses only through the tree;
  `Compat::Hvcc` production (D1 / D2 fixed; B45 DONE, B46 D2 half DONE) — compare-bin 0, Hvcc ≠ Pdparse on exactly the 8 predicted carriers, = hvcc
  8 / 8; the user-abstraction guard (`923c864`) is KEPT: without it test-loadbang compiled with a wrong trace (abstraction box silently dropped), and
  a refusal is the honest state until S6 loads abstractions. w2 (B19 step 10): stripnote / seeded random / makenote / tgl / the empty box from
  `libs/pd` text (5 vectors) + the expect row kind (5 vectors gated); test_select (hvcc ≠ golden, B53) and test_poly (B52) left. Judge: compare-bin
  vs `727bbef` 2388/0 + 768/0 + 336/0; rc scan 7 files all explained; driver 777 files different 0; hvcc cross-check 8/8; FRESH j17b / j18 MATCH 7/7
  first run; j17 refused (B51); the silent drop reproduced (B50). Folds: w2's 7 probe lines + j17b / j18 / j18@1000 → ctlvec-pdlang 175 rows bad=0;
  test_subpatch → `PDLANG_SUPPORTED`. Stability sweep not required (no hvcc pin / container / hvcc-build change). COMPLIANCE: `random` /
  `makenote` + `stripnote` / `tgl` subset trace, 3 new hvcc behaviours, 67 control objects, 80 of 108.
- D96 (cycle 47, judge): **cycle 48 = K=2: `w1-abstractions` ‖ `w2-ctlstrict`.** Of the 23 vectors not gated, 6 need user abstractions / `$N` /
  `$0` / `declare -path` (DESIGN-parser S6), ~8 tables / arrays, 3 GUI atoms, 2 signal↔control, test_poly (tables + `$0` + nested canvases),
  test_select (oracle ≠ golden), test_inlet / test_list_store2 (sub-patch / abstraction + table). S6 is the largest unlock and lives entirely in the
  front end if each abstraction instance is flattened into the parent `Patch` before lowering (as control `pd` sub-patches already are), so w1
  owns only `pdtree.rs` / `pdlex.rs` / `pdparse.rs` / `main.rs` / `lib.rs` / DESIGN-parser. The control breadth that needs no parser or table work
  is exhausted, so w2 turns to strictness and conservative refusals in its usual files: B50 (silent drop of an unknown class — a correctness
  hazard the cycle-47 guard only half closes), B48 (metro-fed `pipe` / `timer`), B51 (escaped-space print labels, unblocked by S4). Disjoint
  files; w2's probes avoid abstractions / `$0` / `$N`; the judge folds vector names and probe lists (nobody else owns `ci/run.sh`). Each worker
  under its own `KIROCREW_SCRATCH/<id>` (B44).
- D97 (cycle 48, judge): **cycle 48 ACCEPTED on the merged worker only; master was the integration base (no reconcile); PART 0 no-op.** The
  collector merged `w2-ctlstrict` (done) and left `w1-abstractions` (blocked, 3 of 6 targets) unmerged, as its prompt requires. `full` EXIT 0 on
  `c10af5c` (303 + 5 tests, refs IDENTICAL, 243/243 in 167.0 s, sweep-err 144/144, ctlvec 175 bad=0). w2 (B19 step 11): B50 (refuse every box
  pdlang does not lower, connected or not; 0 rc changes predicted / measured; B50 DONE), B48 (period-vs-delay timing bound; `q46_q3` /
  `q46_r02` retired, MATCH + long renders; DONE, rest B55), B51 (escaped-space labels = hvcc; DONE, rest B56). Judge: compare-bin vs `d6b1a62`
  2388/0, 804/0 + exactly the 12 retired-row emits, 336/0; rc scan over hvcc `tests/pd/**` 0 changes; FRESH j19 MATCH 7/7 first run + 21 333 lines
  at ×1000; j20a refused (base accepted); `model` PASS. Folds: w2's 16 probe lines + j19 / j19@1000 → ctlvec-pdlang 193 rows bad=0. w1's branch
  is KEPT (not deleted, not merged by the judge — merging a blocked worker past the collector would bypass C3 / D22): the judge measured, on a
  temporary detached merge, that it merges cleanly onto B50 and test_declare / test_local_search / test_dollar_arg / test_route + its 4 probes
  still MATCH; the 3 others refuse exactly as w1 reported. Stability sweep not required (no hvcc pin / container / hvcc-build change).
  COMPLIANCE: `pipe` / `timer` / `print` → subset; NEW behaviour "unknown object class refused, connected or not" PASS. Lowering diagnostics
  name a node index, not `file:line:col` → B57 (Phase 4).
- D98 (cycle 48, judge): **cycle 49 = K=1: `w1-abstractions2`.** The S6 remainder crosses the front end (w1's files) AND `control.rs` (w2's), and
  the branch to land is already built, so one owner does both: merge `cycle48/w1-abstractions` into its own `cycle49/w1-abstractions2` branch
  (reading another branch is allowed; writing it is not), re-gate it on top of B50, then nested-loadbang ordering, `symbol <arg>`, `$` labels.
  No disjoint second task exists: every remaining signal object needs tables, input or signal↔control, and control tables need `control.rs`.
  The cycle-48 branch is deleted by the judge (`-d`) once master contains it.
- D99 (cycle 49, judge): **cycle 49 ACCEPTED; PART 0 no-op; no reconcile needed.** master held only the judge's own golden-first probe
  commit (`d1d2db4`: 6 evidence files, no code, no gate input) beyond the integration base, so `merge --no-ff` was clean and the merged tree =
  `68c74b7` + those files (the folded ctlvec run on it is the gate). `full` EXIT 0 on `68c74b7` (310 + 5 tests, refs IDENTICAL, 243/243 in
  169.1 s, sweep-err 144/144, ctlvec 193 bad=0). w1-abstractions2: B-OP3 S6 DONE (cycle-48 branch merged with no conflict onto B50), several
  loadbangs in hvcc's receiver priority order (`herr35_h09` retired), `symbol <number>` (`__var`), `$0` / `$N` print labels (`herr39_e04`
  retired; B56 `$` half DONE); 2 new refusals (`r49_01`, `r49_02`; hvcc accepts both → B58). Judge: compare-bin vs `8f0a4a3` 2388/0, 852/0 + the
  12 retired-row emits, 336/0; rc scan 14 changes = predicted; 6 targets + 8 probes MATCH 7/7 + ARM, 2 negatives rejected; FRESH j21 / j22 MATCH
  first run. Folds: 6 names → `PDLANG_SUPPORTED` (86), 10 probe lines + j21 / j22 → ctlvec-pdlang; the stale cycle-45 runner self-test
  (`assertNotIn("test_loadbang")`) flipped to `assertIn`. Stability sweep not required (no hvcc pin / container / hvcc-build change).
  COMPLIANCE: NEW `symbol` row (subset trace trace), 4 NEW hvcc behaviours PASS, 68 control objects, 86 of 108. `cycle48/w1-abstractions` and
  `cycle49/w1-abstractions2` deleted with `-d` (contained in master); worktree pruned.
- D100 (cycle 49, judge): **cycle 50 = K=1: `w1-tables`.** The judge ran the 16 remaining run vectors on master (`judge-probes-cycle49/logs/
  remaining.log`): 7 are refused for control tables alone (test_table, test_tabread, test_tabwrite, test_array, test_variable_args,
  test_tabwrite_hv_table, test_extern_table), test_poly / test_list_store2 need tables plus more, 3 GUI atoms (`floatatom`, `hradio`, `vsl`),
  2 signal↔control (`inlet~`/`snapshot~`, `threshold~`), test_select is B53, test_array_long already MATCHES (empty golden; left unfolded until a
  table worker gates it with the rest). Tables are the largest single unlock and need the front end (array records), `control.rs`, `slice0.rs` and
  STATE-ABI together, so one owner (K=1). No disjoint second task: GUI atoms and signal↔control also live in `control.rs`; B-OP1 waits on the
  operator (cache location). Signal-rate table objects stay refused (a later signal cycle).
