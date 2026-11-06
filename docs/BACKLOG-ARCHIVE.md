# pdlang — Backlog archive (append-only)

Finished items moved out of `docs/BACKLOG.md` so the live file stays small.
Grep this file for a specific item ID; never read it whole. Nothing here is open.

## Fully-DONE items moved from Open (auditor, 2026-10-29)

- **B4 — stale `harness/evidence/pdlang_render.o`.** *(RESOLVED cycle 29 — see Done.)* *Deferred:* tooling polish — the committed native `.o` ref is layout-stale since before
  `b94e7ad` (IR == ref; CI does not cmp the `.o`). Re-baseline together with B3 (both touch the patch-less render refs). *Urgent if:* CI starts
  comparing `.o` refs. *Links:* `progress/fragments/w1-unops.md`.
- **B-OP2 — remove the fixed-output commands and the redundant comments in `Project/src/main.rs` (operator, 2026-10-29).** *(DONE cycle 43 (D87) — see Done.)* *(cycle 43: SCHEDULED (`w1-mainclean`, D86) — urgent since cycle 42, when a worker tripped over the dead paths: a pdlang run took `--help` / `-o` as output paths and two ELF files were committed at the repo root (removed by the collector, `211d40e`). See Done / scheduled.)* `main.rs`
  (615 lines, ~91 comment lines) still carries cycle-1..11 entry points that do not take a patch from the command line: the no-subcommand
  default (emits the hard-coded `build_scale_module` smoke IR to `argv[1]`, which is why `--help` became an output file, B35), `render-emit`,
  `render-emit-wasm` and `render-emit-arm` (compile the `test-osc.pd` text embedded in the binary), and `render-emit-patch` (the osc~-only
  parser slice superseded by the graph walk). Every real test goes through `render-emit-mul*` / `render-emit-ctx*` with a `.pd` file. Do:
  delete those entry points and any library code only they reach (`build_scale_module`, `build_slice0_module` if nothing else uses it);
  move `ci/run.sh`'s committed-ref comparison (`harness/evidence/pdlang_render*`) onto the file-based path with `test-osc.pd`, re-baselining
  the refs deliberately if the bytes change; give unknown/missing commands a usage message and a non-zero exit (no file written); and cut the
  per-cycle history comments in `main.rs` down to what a reader needs about the current code (history lives in git, PLAN and PROGRESS).
  This is NOT the clang-style CLI (D57: after the Phase-4 DevX baseline); keep the internal command names until then, but a rename of the
  misleading `render-emit-mul` (it handles every graph) may go here if the gates are updated with it. *Urgent if:* anyone outside the loop
  runs the binary, or a worker trips over the dead paths. *Links:* B35, `Project/src/main.rs`, `ci/run.sh`.
- **B35 — `pdlang --help` is taken as an OUTPUT PATH (cycle 39 judge).** *(DONE cycle 43 (D87) — see Done.)* *(cycle 43: SCHEDULED with B-OP2 (`w1-mainclean`, D86): `--help`/`-h`/no args/unknown command → usage + exit 2, no file written; `--version`. Reproduced by accident in cycle 42 (stray `--help` / `-o` ELF commits).)* Running the binary with `--help` printed the smoke/probe output and wrote a
  native `.o` named `--help` into the cwd. The public CLI is dev-shaped by design until the operator's clang-style CLI work (D57, Phase 4).
  *Deferred:* Phase 4. *Urgent if:* anyone outside the loop runs the binary, or the CLI work starts (then `--help`/`--version` first).
  *Links:* `harness/evidence/judge-probes-cycle39/RESULTS.md` §7.
- **B45 — `pdparse` gives `#X declare` / `#X f` a node ordinal; hvcc and Pd give them none (cycle 45 w2 differential, D1).** *(DONE cycle 47 (D95) — see Done.)* *(cycle 47: SCHEDULED with DESIGN-parser S4, `w1-parsefront`, D94.)* Every later
  ordinal shifts by one, so `#X connect` mis-wires: `test-declare`, `test-dollar_arg`, `test-float`, `test-loadbang`, `test-route` (e.g.
  `test-route.pd` `#X connect 0 0 5 0` reads as the declare record). None is a supported vector today, 0 rows in the 3 corpora. *Deferred:*
  DESIGN-parser S4 fixes it in the new front end with a predicted compare-bin set; patching the old splitter would be throwaway. *Urgent if:*
  one of those vectors is scheduled before S4, or a corpus row uses `declare`. *Links:* `progress/fragments/w2-parser.md`, DESIGN-parser §2.6.
- **B47 — the pdlex corpus driver's manifest holds ABSOLUTE paths in the worker's worktree and scratch (cycle 45 judge).** *(DONE cycle 46 (D93) — see Done: the `pdtree_corpus` driver walks repo- / hvcc-root-relative paths, judge ran it from the central worktree, 769 files, folded into `quick`.)* Re-run by the judge
  from the central worktree in the container: `files=435 panics=0 py_lex_mismatch=0 missing=329` — the 286 corpus paths under
  `../pdlang-worktrees/cycle45-w2-parser/` (not mounted) and 43 scratch anchors/OwlProgram snapshot paths were unreachable, so the
  differential half was NOT reproduced; the driver is `#[ignore]`d and in no `ci/run.sh` tier, and `PDLEX_REPORT` is not passed through
  `ci/container.sh`. *Scheduled cycle 46 with S2 (`w2-parsetree`): a repo-relative / hvcc-root-relative file walk with no scratch manifest,
  runnable from any worktree, and its exact run line for the judge to fold.* *Links:* `harness/evidence/judge-probes-cycle45/logs/pdlex_driver.log`.
- **B48 — a pipe / timer fed by a `metro` (or any self-rearming delay) is REFUSED: the pending bound has no notion of time (cycle 46 w1).** *(DONE cycle 48 (D97) — see Done; the shapes still refused are B55.)*
  `q46_q3` (metro -> pipe + timer) and `q46_r02` (metro-fed pipe): hvcc accepts both (q3: hvcc NONE == the hand golden). pdlang's abstract
  interpretation proves <= 8 pending per `__delay` only by counting, so a pipe whose delay is shorter than the metro period is refused although
  it never holds more than one value. Conservative (never a wrong trace). *Deferred:* cycle 47 widens object breadth; a timing argument (period
  vs delay, both compile-time or run-time f32) is a self-contained extension of the cycle-46 proof. *Urgent if:* a target patch (OwlProgram set)
  drives a `pipe` / `del` from a `metro`, or B19's breadth runs out of non-timed objects. *Links:* `progress/fragments/w1-ctlqueue.md`,
  DESIGN-control-runtime §14, `harness/evidence/ctlqueue-cycle46/probes/q3_metro_pipe_timer.pd`.
- **B51 — a `print` label holding an escaped space (or `$` / backslash / quote) is REFUSED (cycle 47 judge j17).** Since S4 the parse keeps
  `print a\ b` as ONE atom `a b`, as hvcc; the print lowering then refuses it (`print label `a b` ... is not supported`). Conservative (no wrong
  trace); hvcc's own output for such a label was NOT checked. *(DONE cycle 48 (D97) — see Done; `$` labels and a trailing `\ ` remain, B56.)* *Links:* `harness/evidence/judge-probes-cycle47/probes/j17_declare_f_ordinals_escaped_space.pd`.

## Done / scheduled, cycle 48 and earlier (auditor, 2026-10-29)

- **B50 — DONE cycle 48** (D97): `check_lowered_classes` refuses every box pdlang does not lower, connected or not, naming hvcc's own verdict (`ERROR_UNKNOWN_OBJECT`, or `hvcc accepts it` for 119 classes it knows); `declare` / `cnv` / `block~` / named `table` stay accepted (hvcc code quoted). Predicted 0 rc changes on 818 files, measured 0; judge rc scan over hvcc `tests/pd/**` 0 changes; judge j20a (unconnected `foobarxyz 3`) refused, base accepted it.
- **B48 — DONE cycle 48** (D97): a period-vs-delay timing bound proves <= 8 pending for a metro-fed `pipe` / `timer`; `q46_q3` / `q46_r02` retired and MATCH as probes + 1000-iteration renders (8534 / 4267 lines); judge j19 (one metro, `pipe 1` and `pipe 5` > period) MATCH 7/7 first run, 21 333 lines at x1000. Rest: B55.
- **B51 — DONE cycle 48** (D97): `a\ b`, `a\ \ b`, `\ ab`, `a\\b` labels print as hvcc prints them (MATCH); quote / `\,` / `\;` refused (hvcc's own C build fails, quoted); judge j17 (cycle 47's refused probe) now MATCH 7/7. Rest: B56.
- **B45 — DONE cycle 47** (D95): `Compat::Hvcc` gives `#X declare` / `#X f` no ordinal (hvcc `PdParser.py:683-708`), production since S4; the 6 D1 carriers = hvcc's reading (judge cross-check 8/8 with D2); judge j17b (declare / `#X f` between objects) MATCH 7/7, refused by the base binary. Original text under Open.
- **B46 (D2 half) — DONE cycle 47** (D95): escaped space kept as one atom; D3 still Open.

- **B47 — DONE cycle 46** (D93): `pdtree_corpus` (`#[ignore]`) finds hvcc `tests/pd/**` + `libs/**` under the mounted hvcc root, every corpus patch repo-relative and the `@anchors` from the working-tree source text; judge run from the CENTRAL worktree: 769 files, 0 panics, 0 missing, different 0; folded into `ci/run.sh quick`. Original text under Open.
- **B-OP2 + B35 — DONE cycle 43** (D87): the no-subcommand default, `render-emit`, `render-emit-wasm`, `render-emit-arm`, `render-emit-patch` and their only-reachable library code (`build_scale_module`, `probe_triple`, `build_slice0_module`, `build_module_from_patch`, `routing_from_patch`) deleted, `main.rs` 615 → 383 lines; refs + `bench.sh` on `render-emit-mul* test-osc.pd`, re-baselined with native + arm `.text` byte-identical (judge-checked, `harness/evidence/judge-probes-cycle43/logs/refs_rebaseline_check.txt`); `--help`/`-h`/no args/unknown → usage + exit 2, no file written, `--version` exit 0, gated `cli_hygiene` leg. Left: stale doc comments in `pdparse.rs` (scheduled with w1-ctllist, cycle 44). Original text under Open.
- **B38 — DONE cycle 42** (D85): `Signal::OscSig` = `__phasor~f` + the osc~.pd cosine stage (2 fma, 0 fast-math); o1–o7 gated, `herr36_e07/e08` replaced by `herr42_e01/e02`; judge j42s (3 cascaded signal-rate `osc~`, fan-in freq, `mtof~`→`clip~`→`osc~`) × 4 geometries 4/4 inf. Original: - **B38 — a signal-rate `osc~` frequency inlet is REFUSED (cycle 41 judge).** `mtof~` → `osc~` (and any signal into `osc~` inlet 0) hard-errors (`only a constant osc~ <f> or loadbang-schedule messages into its frequency / phase inlets are supported`, row `herr36_e07_osc_signal_in`); FM / signal-driven oscillators are common in the OwlProgram target set (G1/G2). Found by the judge's j41s probe (worked around with `phasor~`). *Scheduled cycle 42 (`w2-oscsig`, D84): lower hvcc's signal-input `__osc~f` op for op.* *Links:* `harness/evidence/judge-probes-cycle41/RESULTS.md` §3.
- **B37 — DONE cycle 41** (D83): a control self-connection is refused under a NEW diagnostic (`del` exempt, keeps `herr35_h10`); row `ctl41_e01_b37_self_connect` gated in `sweep-err`. Original: **B37 — a control object connected to its OWN inlet: hvcc CRASHES, pdlang accepts (cycle 40 judge).** `+ 1` outlet → its own cold inlet: hvcc fails at generation (`hv2ir/HeavyLangObject.py:262 replace_connection: ValueError ... is not in list`), pdlang compiles it (rc 0) — an accepted-language divergence with no oracle (same class as B34). Through a `t f` hvcc compiles and pdlang matches (judge j5). *Scheduled cycle 41 (`w2-ctlmsg`, D81): refuse a control self-connection with a NEW diagnostic.* *Links:* `harness/evidence/judge-probes-cycle40/RESULTS.md` §2, `probes/j5x_selfcold_hvcc_crash.pd`.

- **B33 — DONE cycle 41** (D83): `__log2~f` = external `logf` (`nobuiltin`) + `fmul 0x3FB8AA3B`; `ftom~` / `powtodb~` / `rmstodb~` lowered, probes l1–l8 gated, judge j41s 4/4 inf. ARM newlib `logf` agreement still UNKNOWN (R15). Original: **B33 — `ftom~` / `powtodb~` / `rmstodb~` refused: they need hvcc's `__log2~f` (cycle 38 w1).** *(cycle 41: LOWERING scheduled — `w1-log2` implements `docs/DESIGN-log2.md` §3 (`logf` call + `fmul`, no fast-math) and the 3 abstraction bodies, D81.)* *(cycle 40 DONE (D80): characterised — scalar `HV_SIMD_NONE` = `1.442695040888963f * logf(x)`, SSE/NEON bit-trick approximations, AVX `hv_assert(0)`; `logf` 0 differing glibc / emcc / wasi-libc on 35 067 142 inputs; ARM newlib agreement UNKNOWN (R15).)* *(cycle 40: CHARACTERISATION scheduled — `w2-shimlog2` reads + quotes hvcc's `__log2~f` and writes the lowering recipe; no `Project/` change, D79.)* *Deferred:* `__log2~f`'s body (an
  approximation or `log2f`?) was not read; its libm risk is R15's. *Urgent if:* a target patch uses one, or the next signal-breadth cycle.
  *Links:* `harness/evidence/sigbr-cycle38/herr/e03_ftom.pd`.
- **B34 — DONE cycle 40** (D80): `pdparse::check_nonfinite_args` refuses `inf`/`infinity`/`nan` creation-arg text (string-arg classes exempt) under a NEW diagnostic, 6 `expect=error` rows; `sig~ 1e39` accepted + swept (s3). Original: **`inf` / `nan` creation-arg TEXT is accepted by pdlang but refused by hvcc (cycle 39 w2 B29 finding).** hvcc fails at generation on
  all 12 probes (`Cannot convert argument "None" into float.`); pdlang accepts 10 (all but `delwrite~`). An accepted-language divergence: pdlang
  compiles patches hvcc cannot. *Scheduled cycle 40 (`w1-ctlbinop`, D79): refuse with a NEW diagnostic + `expect=error` rows; numeric overflow
  (`1e39` → inf) stays accepted (16/16 bit-exact).* *Links:* `harness/evidence/sweepfix-cycle39/b29/B29-FINDINGS.md`.
- **B36 — DONE cycle 40** (D80): weak stderr `pdlang_host_print` in the 4 signal shims (wasm under `-DPDLANG_PRINT_HOOK`, so the linked `.wasm` ref stays IDENTICAL); q1–q4 + judge k6 swept ok; corpus gating of the q-probes = cycle 41 (`w1-log2`). Original: **the signal render/ctx shims do not define `pdlang_host_print`, so a print + signal patch cannot be a `corpus.txt` row (cycle 39 w1).**
  Its link fails; p3's trace is gated (ctlvec-pdlang) but its audio is not. *Scheduled cycle 40 (`w2-shimlog2`, D79):* a no-op hook in the four
  signal shims, every existing row byte-identical, print + signal probes swept in w2's evidence corpus (gated by w1/judge the cycle after).
- **B29 — DONE cycle 39** (characterised, D78): 31 probes; numeric args 16/16 bit-exact (overflow → ±inf, 3.4028236e38 → inf, 1e-46 → 0, 1e-40
  denormal kept); `inf`/`nan` text → B34; delwrite~ 1e39 / 1e-46 / −0 crash hvcc's own render (pdlang refuses all 5); `osc~ 1e39` native vs emcc
  hvcc disagree (float→int UB), pdlang matches each target. Original:
  - **B29 — out-of-f32-range / non-finite creation args are not probed (cycle 37 w1).** `arg_f32` parses Rust's shortest repr to f32, so `1e39`
  becomes `inf` like a C `1e+39f` literal — but no patch with such an arg was rendered against hvcc, and `inf`/`nan` text args (Python prints
  `inff`, invalid C) were not checked. *Deferred:* no real patch carries one. *Urgent if:* a target patch or hvcc test uses a huge arg.
  *Links:* `docs/DESIGN-args.md`, `progress/fragments/w1-argexact.md`. *Cycle 39: characterisation scheduled with B30 (`w2-sweepfix`,
  D77) — inf outputs need B30's scoring first; findings only, no `Project/` change.*
- **B30 — DONE cycle 39** (ACCEPTED, D78): `sweep.py` `snr_x` — identical → inf; every ±inf/NaN position must match (NaN payload counted, not
  gated); SNR over the finite rest; same rule for intra-hvcc columns. Judge: k4 × 4 geometries ok (was −inf), NEW NaN probe m1 × 4 ok, unit check of
  the mismatch cases. Original:
  - **B30 (original) — `sweep.py` scores a render that contains ±inf/NaN as −inf dB even when it is BIT-IDENTICAL to hvcc (cycle 38 judge).** Judge k4
  (`mtof~`/`dbtorms~`/`dbtopow~` across their clamps) @ 48000/480/100: pdlang == all 4 native + 2 emcc hvcc builds byte for byte, 10 421 `+inf`
  samples (hvcc's own overflow), yet natM/natC/wasmM/wasmC print −inf and the row FAILs; the intra-hvcc column prints inf. Blocks gating any
  patch whose hvcc output is non-finite (and probing B29). *Scheduled cycle 39 (`w2-sweepfix`, PLAN D77).* *Links:*
  `harness/evidence/judge-probes-cycle38/RESULTS.md` §2.
- **B31 — DONE cycle 39** (ACCEPTED, D78): hvcc's dead send/throw chains found by a backward liveness pass over process(); fma check
  `live <= pdlang <= all` (equality when no dead fma; plain count on any parse fallback). Judge ruling: the RANGE is accepted — a dead chain
  cannot change a sample, which the render columns still check bit for bit. Original:
  - **B31 (original) — a `throw~`/`s~` with no reader renders exactly but fails the sweep's fma-count check (cycle 38 w1 finding).** hvcc keeps the dead send
  chain (its fmas count), pdlang drops it. Not a render defect; the structural check's rule for dead code is undefined. *Scheduled cycle 39
  (`w2-sweepfix`, investigate + fix the rule if it is unambiguous, D77).* *Links:* `progress/fragments/w1-sigbr.md`,
  `harness/evidence/sigbr-cycle38/tc10_nocatch_notgated.pd`.
- **B19 (partial) — cycle 38 ACCEPTED (D76):** the `tests/pd/control` oracle runner + inventory + `docs/DESIGN-control-runtime.md` landed (hvcc side; judge reproduced MATCH 98 / DIFF 1 / run-error 2). Item stays Open.
- **B27 — DONE cycle 37** (ACCEPTED, D74): every creation-arg / message-float site uses hvcc's C float literal (`slice0::arg_f32` = `control::c_float_literal`); `docs/DESIGN-args.md` 19-row inventory; f1 47 723 → 0 differing (gated row); judge t1–t4 × 4 geometries 16/16 0 differing, base 4 bar FAILs + 11 inexact (`harness/evidence/judge-probes-cycle37/RESULTS.md`). Out-of-f32-range args → B29.
- **B27 — fractional creation args are not bit-exact (cycle 36 w1 finding; judge reproduced) — scheduled cycle 37 (`w1-argexact`, PLAN D73).**
  `osc~ 440.1` + `osc~ 1000.3` → 90.85 dB, 47 723 differing vs native AND emcc hvcc (passes the > 90 dB bar only just). pdlang derives the
  phase increment from the f64 arg; hvcc's generated C carries the f32 literal. Not a core-library defect (pdlang's own conversion), so it is
  fixed, not parked. Every object that turns a creation arg into f32 math is suspect. *Links:* `harness/evidence/dacargs-cycle36/f1_osc_fracarg_finding.*`,
  `harness/evidence/judge-probes-cycle36/RESULTS.md` §6.
- **B24 — DONE cycle 36** (ACCEPTED, D72): `dac~` args per hvcc `HLangDac.reduce()`; judge r1/r2/r4/r5/r6 × 4 geometries 0 differing, r6 on
  the base build −3.01 dB; > 2 channels refused (→ B28).

- **B24 — `dac~` channel arguments are IGNORED (inlet k → channel k) — scheduled cycle 36 (`w1-dacargs`, PLAN D71).** hvcc
  (`HLangDac.py` `reduce()`) routes inlet i to output channel `args.channels[i] - 1`, so `dac~ 2` / `dac~ 2 1` render on other channels in hvcc
  than in pdlang — a silent G1 defect for any patch with non-identity args (found cycle 35, w1-line's limits). *Links:* `progress/fragments/w1-line.md`.
- **B21 — DONE cycle 35** (ACCEPTED, D70): `sweep.py`'s ARM check subtracts all-literal-operand IR fmas; `harness/test_sweep.py` 13 OK (judge ran it in
  `full`); o5 rows pass. 
- **B21 — scheduled cycle 35 (`w2-sweepfix`, PLAN D69).** Original:
  > - **B21 — `sweep.py` ARM structural check misfires on a constant-folded fma (cycle 34 w1).** On w1's `o5_negzero_fanin` the ARM backend
  >   folds an all-constant `llvm.fma.f32`, so `vfma.f32 0 != IR fma 1` fails the row although every sample matches; same on the base build. *Links:* `progress/fragments/w1-outfix.md`, `harness/evidence/outfix-cycle34/`.
- **B3 — DONE cycle 34** (ACCEPTED, D68): every `pdlang_render` alloca hoisted to `entry`; judge scan 0 outside `entry` over 856 `.ll` (base 61);
  bs-1 wasm renders at 44100/1/20000 run (base trap). R23 CLOSED.
- **B3 — scheduled cycle 34 (`w1-outfix`, PLAN D67), together with R27 (dac~ `+ 0.0f`).** Both change every render ref, so they share ONE
  re-baseline. Original:
  > - **B3 — in-loop `alloca` in `pdlang_render` (R23).** *Deferred (cycle 27 judge, after the operator's backlog rule):* the per-block loop of the
  >   whole-render oracle path (patch-less + graph-walk render) allocates on every block (w2: wasm traps at 5000 blocks); the shipping ctx ABI
  >   (`pdlang_process`) is clean and CI renders 100 blocks. Small, well-understood fix (hoist allocas to `entry`). *Urgent if:* any harness/CI
  >   render geometry grows past ~2000 blocks, or `pdlang_render` becomes a product surface. *Links:* PLAN R23; judge IR scan in PROGRESS cycle 27.
  >   *Cycle-32 update:* the urgency condition is now MET in practice — w1-delay hit a wasm stack overflow (rc 134) at 48000/1/9000 blocks while
  >   testing delays at bs 1, reproduced on base `19ab6bf` (worker; the judge's 48000/1/3000 wasm rows ran fine). Not scheduled in cycle 33 only
  >   because `w1-vd` owns `Project/src/slice0.rs` this cycle; **planned for cycle 34** (hoist to `entry`, re-baseline the render refs once, classify the IR diff).
- **B14 — DONE cycle 33** (ACCEPTED, D66): `vd~`/`delread4~` lowered; judge 5 fresh probes × 4 geometries + w1's 10 at 96000/64 → 40/40
  inf (wasm vs emcc), 5 hard errors, `--compare-bin` 1032/1032; verbatim `test-vd.pd` (silence) passes.

- **B14 — scheduled cycle 33 (`w1-vd`, PLAN D65).** Original:
  > - **B14 — `vd~` / `delread4~` (variable delay).** Signal-rate read head, int casts, interpolation and the table `mirror` slot
  >   (`docs/DESIGN-delay.md` §6, not modelled). *Deferred:* fixed `delread~` (cycle 32) first. *Urgent if:* cycle 32 lands fixed delays
  >   (then it is the next delay step), or a target patch needs it. *Links:* `docs/DESIGN-delay.md`, `tests/pd/signal/test-vd.pd`.
- **B12 — DONE cycle 32** (ACCEPTED, D64): `harness/sweep.py` + `harness/corpus.txt` + `ci/run.sh sweep` committed; judge ran it on the merged tree
  (73/73 + delay patches) and used `--compare-bin` (876/876). Geometry option + gating in `full` = cycle 33 `w2-sweep2` (R14).

- **B12 — scheduled cycle 32 (`w2-sweep`, PLAN D63).** (see DONE above) Original:
  > - **B12 — re-proof sweep scripts are not committed tooling.** Each judge/worker re-proof (cycles 29, 30) used its own sweep script in
  >   `harness/evidence/judge-probes-cycle*/` or scratch. A committed `harness/sweep.py` (all anchors × all targets × both oracles) would make the
  >   re-proof one command and is a natural Phase-4 / R14 step. *Urgent if:* R14 is scheduled, or a toolchain bump needs another full re-proof.
  >   *Links:* PLAN R14; `harness/evidence/judge-probes-cycle30/sweep30.py`.
- **B6 (High priority) — COMPLETE, cycle 30 (PLAN D60).** Part 1 ACCEPTED cycle 29 (D58), part 2 ACCEPTED cycle 30: emcc 6.0.13 pinned in
  `pdlang-ci:c30`, CI wasm leg gates on the emcc oracle, every wasm row re-proven (judge 110/110 inf, 0 differing). Original item text:
  > - **B6 — upgrade to recent LLVM, Rust, wasi-sdk and the other dependencies.** *Added by the operator, 2026-10-28: we should not
  >   be working against very old tools and libraries.* This **supersedes D28**, which had deferred the LLVM bump to Phase 4.
  >   Current pins and why they exist (`docs/TOOLCHAIN.md`): system LLVM **11.1** (Amazon Linux 2 `amzn2-core`), `inkwell 0.4` with
  >   feature `llvm11-0`, wasi-sdk **12** (newer wasm-ld needs glibc ≥ 2.27; the host has **2.26**), ARM GNU **10.3.1** (same glibc
  >   limit), wasmtime **13**. Rust is already current (1.99.1) and hvcc is current (v0.17.3).
  >   - *Root cause:* the AL2 host's glibc 2.26 is what forces the old pins, so bumping version numbers alone won't work. The
  >     expected route is a **pinned, reproducible build container** (recent Debian/Ubuntu base; Docker is available on the host)
  >     carrying a recent LLVM release, a matching `inkwell` (or `llvm-sys`) version and feature flag, a recent wasi-sdk, a recent
  >     ARM GNU toolchain, a recent wasmtime, and the emcc used by the D54 oracle. `ci/run.sh` runs inside it. If the judge finds a
  >     better route, record why in PLAN.
  >   - *Definition of done:* every pin in TOOLCHAIN.md is updated to a recent release and recorded with an exact version or digest.
  >     The full gate passes under the new toolchain. Every existing parity row (native, wasm, ARM) is **re-proven**, not carried
  >     over (C6). Any emitted-IR or object differences caused purely by the new LLVM are re-baselined deliberately, with the
  >     reason recorded. LLVM-API breakage in pdlang is fixed directly, with no compatibility shims kept for LLVM 11.
  >   - *Folds in:* B5 (a fixed wasi-libc `fmaf` lets `Project/src/wasmfma.rs` be deleted), B2 (the helper's call cost goes with it),
  >     and the in-process IR passes / fast-math lever D28 was waiting for. Per the operator's core-library rule, minor output
  >     differences caused by the new toolchain are noted and backlogged, not worked around.
  >   - *Suggested split (judge decides):* (1) build container + LLVM/inkwell + Rust deps, with native parity re-proven;
  >     (2) wasi-sdk + wasmtime + ARM toolchain, with wasm/ARM parity re-proven and the fmaf helper removed.
  >   - *Links:* PLAN D28, D54, R20, R22; `docs/TOOLCHAIN.md`; BACKLOG B2, B5.
  >   - *Scheduled (judge, cycle 28 → PLAN D56):* part 1 = cycle 29 `w1-toolchain` (container + LLVM/inkwell + all recent tools, native parity re-proven);
  >     part 2 = cycle 30 (B5 helper removal, CI wasm leg on the emcc oracle, every wasm row re-proven once). Stays here until part 2 is accepted.
  >   - *Part 1 ACCEPTED (judge, cycle 29 → PLAN D58, master `e44432b`):* container `pdlang-ci:c29` (LLVM 23.1.4 / inkwell 0.11 `llvm23-1`, Rust 1.99.1,
  >     wasi-sdk 34, wasmtime 50, ARM GNU 15.2.1, gcc 13.3, Python 3.12.3); native render+ctx 94/94 inf, ARM 94/94 link, wasm 94/94 inf vs container
  >     native-hvcc (judge's own sweep). Part 2 scheduled cycle 30 (`w1-wasm-reproof`, D58): emcc pinned into the container, CI wasm leg on the emcc
  >     oracle, B5, every wasm row re-proven.
- **B5 — DONE cycle 30.** wasi-sdk 34 `fmaf` is correctly rounded (worker 0/6,500,002; judge own 0/4,000,000, naive-double control 374,401);
  `Project/src/wasmfma.rs` deleted, wasm fma = `llvm.fma.f32` → libc `fmaf`. Original: **B5 — upgrade wasi-sdk and drop the `@pdlang.fmaf.cr` helper (R20/R22). (Folded into B6.)** *Added by the operator, 2026-10-28.* wasi-sdk-12's
  `fmaf` is musl's pre-1.2.3 version (7,705 wrong of 2,000,002 near-halfway triples); wasi-libc took musl 1.2.3 in May 2022
  (commit `5d8a140`), and emcc 6.0.13's `fmaf` measured 0 mismatches (`harness/evidence/operator-emcc-fmaf/`, PLAN D54). Upgrade to a
  wasi-sdk with fixed `fmaf`, re-measure it, then delete `Project/src/wasmfma.rs` so wasm fma goes back to a plain libc call. That also
  removes B2's call overhead. The helper is the kind of elaborate core-library workaround the operator rule now forbids, so remove it,
  don't extend it. *Check first:* that the newer wasi-sdk still links against pdlang's LLVM-11 objects; if not, pair this with the
  Phase-4 LLVM bump (D28). *Urgent if:* Phase 4 opens, wasm becomes a benchmarked category, or the helper needs any further change.
  *Links:* PLAN R20, R22, D54; BACKLOG B2.
- **B2 — RESOLVED cycle 30** (went with B5: no helper call any more; worker test-osc wasm 16.1 → 11.6 ns/sample, not judge-timed). Original: **B2 — wasm fma helper cost (R22).** *Deferred (cycle 27 judge):* every wasm fma is a call to `@pdlang.fmaf.cr` (no IR inliner on LLVM 11);
  w2 measured test-osc wasmtime 7.7 → 13.2 ns/sample (unreproduced). Perf work belongs to Phase 4 (IR opt / inlining) and wasm is not a
  benchmarked G4 category yet. *Urgent if:* wasm becomes a benchmarked category, or Phase 4 opens. *Links:* PLAN R22, `harness/evidence/wasmfma-cycle27.txt`.
- **B1 — CLOSED cycle 30** (R21 closed): against the emcc oracle exp~ wasm is inf / 0 differing (judge j1, j8; worker k2_exp, j1); emcc-hvcc ==
  container native-hvcc bit-for-bit on all 55 judge patches. The old gap was host glibc 2.26 only. Original: **B1 — wasi `expf` not correctly rounded (R21) + the wasm-oracle question (D52).** *Cycle-29 judge update: on judge j1 (exp~) the wasi-sdk-34
  render == emcc-hvcc == container glibc-2.39 native hvcc (0/96000 differing); only host glibc 2.26 differs (54 samples, 178.81 dB). Expected to
  close with the cycle-30 wasm re-proof — decide there, no code.* *Operator ruled 2026-10-28 (PLAN D54): the wasm oracle becomes hvcc's C compiled with emscripten/emcc — re-evaluate B1 against that oracle when it lands. Cycle 29 w2 builds the oracle and measures one exp~ patch against it; the decision on B1 is cycle 30.* *Deferred (cycle 27 judge):* exp~ on wasm is
  170–180 dB vs the native-hvcc oracle — a PASS (> 90 dB); a pdlang CR `expf` would chase glibc, not hvcc, and hvcc built for wasm would call
  the same wasi `expf`. *Urgent if:* the operator rules the wasm oracle must be bit-identical to native hvcc, or a wasm render drops below
  ~120 dB. *Links:* PLAN R21, D52; `harness/evidence/unops-cycle27-native.txt` §3.

- **B6 part 1** — ACCEPTED cycle 29 (PLAN D58). **B6 part 2 + B5** — scheduled cycle 30 (`w1-wasm-reproof`).
- **D54 emcc oracle** — built + validated cycle 29 (`harness/emcc_oracle.py`, ACCEPTED, D58); CI switch scheduled cycle 30.
- **B4** — RESOLVED cycle 29: the re-baselined native `pdlang_render.o` == what CI emits on this host (judge `ci/run.sh full`: IDENTICAL); still
  reported-not-gated because it is host-cpu dependent.

- **B6 part 1** — scheduled cycle 29 (`w1-toolchain`, PLAN D56); part 2 planned cycle 30.
- **D54 emcc oracle** (operator decision, not a backlog item) — scheduled cycle 29 (`w2-emcc-oracle`).

## Done / scheduled, cycle 56 and earlier (auditor, 2026-10-30)

- **B19 step 12 + B56 `$` half — DONE cycle 49** (D99): several loadbangs in hvcc's receiver priority order (`herr35_h09` retired, sweep vs hvcc inf); `symbol <number>`; `$0` / `$N` print labels (`herr39_e04` retired, MATCHES as probe e04c49). New refusals `r49_01` (loadbang priority arg beside another loadbang) and `r49_02` (`symbol <word>`): hvcc accepts both = pdlang limits.
- **B59 — DONE cycle 51** (`w1-gui`, D101 ruling): `pdtree::array_decls` finalizes an `#X array` at its canvas's `#X restore` or the next
  `#X array` (pd2hv `finalize_array`, extend by `max(d, n) - d` zeros, length = number of values; the last array of a ROOT canvas is never
  finalized); judge j23 MATCH 7/7 + ARM (judge re-run), worker g51d MATCH; compare-bin vs `f3354ea` corpus 2388/0, negative 336/0.
- **B19 step 13 (control tables) — DONE cycle 50** (D101 ruling): `table`, `#X array` + `#A`, `tabread`, `tabwrite` (incl. `set`, the
  creation-arg clamp) folded in the static + timed simulation, f32 copies in the ctx state (STATE-ABI 4s); 8 run vectors + test_tabread_no_args
  (expect row) gated (94 run vectors); compare-bin vs `19b1314` 2388/0, 864/0, 336/0; rc scan 16 changes, all 15 -> 0 = predicted; judge j24
  (public table, two abstraction writers) MATCH 7/7 first run; judge j23 found B59. 9 NEW refusal rows r50_01..09 (sweep-err 153).
- **B19 step 14 (GUI atoms) — DONE cycle 51** (D101 ruling): `control::desugar_gui` — floatatom → `f` (init 0), nbx / hsl / vsl / hradio /
  vradio / knob → `float 0`, named bng / tgl names cleared, generated send / receive appended after every `#X connect` (per canvas / instance);
  test_float + test_gui MATCH 7/7 + ARM (judge re-run, folded: 96); test_gui_send_receive refused only for `r nine_s` (no in-patch sender →
  D102 / cycle 52); judge j25 (GUI in a `pd` sub-canvas + floatatom init) and j26 (nbx bang before a value, tgl fed 0) MATCH first run; rc scan
  4 changes = predicted; s48_r06 retired, r51_01..04 new (sweep-err 156).
- **B62 + the cyclone signal suite (first half) — DONE cycle 56** (cycle 56 ruling): the timed-table bound retries a too-large tree with an
  8 kHz sample-rate floor (`TimedPlan::sr_floor`, STATE-ABI "Cycle 56"); several root `snapshot~`s in hvcc's signal order; the cyclone
  comparison (fcmp + select) and bitwise (fptosi + op + sitofp) signal objects; messages into the bitwise abstractions dropped as hvcc's C
  does. 7 of 13 non-skipped `tests/test_signal_cyclone.py` vectors MATCH 7/7 + ARM; j30 (the B62 shape) MATCHES; judge j39 MATCH first run;
  test-lt-gt / test-lte-gte / j30 = hvcc at 44.1 / 22.05 / 11.025 / 4 kHz. Leftovers → B65; transcendental half SCHEDULED cycle 57.
- **B60 step 2 (host output + MIDI output objects) — DONE cycle 55** (cycle 55 ruling): optional host import
  `pdlang_host_send(ctx, send_hash, ts_samples, floats, n)` (hvcc's `sendHook`), declared only in a module that sends to an `__hv_*out` name;
  `noteout` `ctlout` `bendout` `pgmout` `touchout` `polytouchout` (+ pack / channel forms) as hvcc's libs/pd text on the run-time queue; the
  extern send reaches the hook before in-patch receivers (p55d). 13 of 13 non-skipped test_midi_out vectors MATCH 7/7 + ARM (judge re-run,
  folded into `ci/run.sh midivec`: 43 rows); judge j35b (ctlout cold inlets + loadbang order), j36 (metro / run-time queue → hook), j37 (channel
  clamp, list forms, `%.0f` half-way values) MATCH first run; compare-bin vs `1ff9f56` 2388/0, 1008 + r54_04 x6, 336/0; rc scan 26 = predicted;
  r54_04 retired, r55_01..04 new (sweep-err 172). Rest of B60: `midiout` (raw bytes + `__hv_midioutport`; test_midiout has no golden),
  `@hv_param` / `@hv_event` / OWL parameters, MIDI coupled to the signal graph (r54_01), symbol / bang host atoms (B63).
- **B60 step 1 (host message input + MIDI input objects) — DONE cycle 54** (cycle 54 ruling): `pdlang_send_message(ctx, hash, delay_ms, atoms, n)`
  (hvcc's 32-bit receiver hash, ts formula, FIFO after the loadbang), `harness/midi_vectors.py` (hvcc native + emcc, pdlang native + wasm, ARM
  link; gated as `ci/run.sh midivec`, a leg of `full`), the MIDI input objects as hvcc's libs/pd text. 13 of 14 test_midi vectors MATCH 7/7 + ARM
  (judge re-run); test_midiin oracle-blocked (D103: hvcc's own test never sends `__hv_midiin`, hvcc prints 0 of 465 golden lines, judge re-run);
  judge j32 (bendin / `bendin 2` / `pgmin 1`, delayed send listed first), j33 (notein re-triggering a `del`), j34 (touchin beside a loadbang metro,
  fractional delay) MATCH first run; compare-bin vs `3ed8c2d` 2388/0, 990/0, 336/0; rc scan 28 = predicted; r54_01..04 new (sweep-err 169).
  Rest of B60: `@hv_param` / `@hv_event` / OWL receives, MIDI coupled to the signal graph (r54_01), symbol / bang host atoms (B63). Original text:
  - **B60 — no host message-input ABI: a `receive` with no in-patch sender can never fire in pdlang (cycle 51 judge, D102).** hvcc exposes
    every extern receiver to the host (`hv_sendMessageToReceiver` / `hv_sendFloatToReceiver`, parameter hashes); pdlang's ctx ABI has only
    `pdlang_init` / `pdlang_process`. From cycle 52 such a receive is lowered as "never fires" with a `warning:` (the observable trace of hvcc's own
    tests); `@hv_param` / `@hv_event` receives stay refused. *Deferred:* no hvcc test vector drives host input, so there is no oracle row yet.
    *Urgent if:* the OwlProgram corpus work starts (OWL parameters arrive as `r <name> @owl ...` / `@hv_param` receives), or any target needs knob /
    MIDI input. Needs a STATE-ABI entry point + a harness driver that sends the same messages to hvcc and pdlang. *Links:* PLAN D102,
    `harness/evidence/judge-probes-cycle51/RESULTS.md`.
- **B19 step 16 (signal → control) — DONE cycle 53** (cycle 53 ruling): `snapshot~` (`__sample~f`: the sample of its last message, output
  one sample later), the sub-patch `inlet~` control half (outlet 1), `threshold~` (`__schmitt~f`, per sample, dead times; hvcc's `set` is a
  no-op) on the timed path. test_inlet + test_threshold MATCH 7/7 + ARM (judge re-run, folded: 99); judge j29 (phasor~ 440 across a block),
  j30b (one sig~ into threshold~ + snapshot~, right-inlet reset), j31 (same-instant set + snapshot, float message) MATCH first run; j30 found
  B62; compare-bin vs `2036e2b` 2388/0, 942/0, 336/0; rc scan 4 = predicted; r53_01..08 new (sweep-err 165).
- **B19 step 15 (receives with no in-patch sender, D102) — DONE cycle 52** (D102 ruling): a control `r` with no in-patch sender and no
  path to a signal object never fires, with one clang-style `warning:` per name; `@hv_param` / `@hv_event` stay refused (B60); the only
  run-time-named sender (`list store` `send`) is simulated, so "no sender" is proven; `list store` `send <name>` lowered as a DEFERRED delivery
  at the next block (hvcc's input queue). test_gui_send_receive MATCH 7/7 + ARM (judge re-run, folded: 97); test_list_store2 is oracle-blocked
  (B43: hvcc's own emcc build ≠ golden), its UAF-free twin p52e MATCH; judge j27b (list store send + in-patch `s` to one `r`) and j28 (host-less
  `$0` receives in two instances) MATCH first run; compare-bin vs `e31f521` 2388/0, 918 + 18 retired-row emits, 336/0; rc scan 2 = predicted;
  herr39_e02 / herr44_e05 / r51_04 retired, r52_01..04 new (sweep-err 157). Judge j27 found B61.

## Done / scheduled, cycle 67 and earlier (auditor, 2026-10-31)

- **B72 (= B-OP3 S5) — DONE cycle 62** (cycle 62 ruling): `inlet~` / `outlet~` in `pd` sub-canvases (nested, and signal user
  abstractions) flattened in pdlang's own front end as hvcc does (x-ranked lets per canvas, let = pass-through, fan-in in hvcc's fold
  order, `does_process_signal`); the root-level ERROR_NO_TOPLEVEL_SIGNAL_LETS refusal kept. judge j48 + the worker's p62a / c / d / e / f
  + judge j50 / j51 / j52 audio inf dB vs hvcc native + emcc; sweep rows s62a-d inf; every other patch byte-identical. hvcc's
  `test-00-fire.pd` / `test-01-fire.pd` now stop at `env~` / `random`. Leftovers → B74. *Links:* `progress/fragments/w1-sigsub.md`,
  `harness/evidence/judge-probes-cycle62/RESULTS.md`, DESIGN-parser §2.14.
- **B54 (seeded-from-the-build `random`) + B70 (queue → `line~`, queue → `bp~` frequency) + `#X msg` with `,` — DONE cycle 63**
  (cycle 63 ruling, `w1-fire1`): `random` on the run-time queue seeded from hvcc's baked `cRandom_init` seeds (`--random-seed` on the
  internal `render-emit-*` subcommands, read by `param_vectors.py`), `,` message boxes reached on the queue, queue → `line~`
  (HvSignalLine), queue → `bp~` centre frequency (bp~.pd f32 chain). hvcc's speed patches **test-01-fire and test-03-fire MATCH** native +
  emcc (inf); 9 corpus-errors rows retired; judge j54 MATCH. Leftovers → B75 (random), B70 (other queue → signal targets).
- **B-OP5 step 1 (FascinationMachine: mount, `ci/run.sh fm` report, blocker census, first blockers) — DONE cycle 65** (cycle 65
  ruling, `w1-fm1`): read-only corpus mount + report-only `ci/run.sh fm`; census (`harness/evidence/fm1-cycle65/census*.txt`);
  `#X coords` in an abstraction dropped as pd2hv does; a number object class's extra args dropped; `$N` class and `pd` sub-canvas in an
  abstraction needed no code. Probes p65a-d, judge j59 / j60 PASS. Still 0 of 5: I / II / III stop at `delwrite~`, V at `s~` inside a
  signal sub-patch (B74 (b), 4 of 5), IV at its array sub-canvases.
- **B-OP5 step 2 (B74 (b): order-dependent signal classes inside a signal sub-patch) — DONE cycle 66 for the delay family** (cycle 66
  ruling, `w1-fm2`): `delwrite~` / `delread~` / `delread4~` / `vd~` inside a signal sub-patch / abstraction emitted in hvcc's per-graph
  order (`HvGraphs::before`, `hv_delay_seq`), `$0` delay names per abstraction instance; p66a-f + r62_04 + judge j61-j63 aN / aW inf, n66 /
  jn62 rejected; r62_04 retired. `s~` / `r~` NOT done (carried to step 3). Still 0 of 5.
- **B-OP5 step 3 (I / II / III's host-parameter + signal-edge blockers) — DONE cycle 67** (cycle 67 ruling, `w1-fm3`):
  PARAM_SIGNAL_REFUSAL names the queue's true cause (B26 text kept); dev census `pdlang dev queue-diag --all`; fed unnamed `tgl`,
  `phasor~` frequency and host-parameter-armed `snapshot~` on the run-time queue; p67a-h + r59_02 / r59_05 + judge j67a / j67b inf,
  n67 / n67s / jn67 rejected; r59_02 / r59_05 retired. `s~` / `r~` in a sub NOT done (V). Still 0 of 5.
- **B70 part (signal → control on the run-time queue: `env~`) + `moses` on the queue — DONE cycle 64** (cycle 64 ruling, `w1-fire2`):
  `env~` as HvSignalEnvelope HV_SIMD_NONE (hanning weights with libm `cosf`, `logf` dB, stamp = process() start + 1); `moses` needed no new
  code. hvcc's speed patches **test-00-fire and test-10..15-obj-* MATCH** native + emcc (inf); probes p64a-e, judge j56-j58 (overlapping
  shift, one-argument period clamp, mid-block send into the signal graph) PASS. Leftovers → B76. test-02-fire next blocker: a control
  sub-patch `outlet` (R28).
- **B-OP3 S6 — DONE cycle 49** (D99): `cycle48/w1-abstractions` landed through `cycle49/w1-abstractions2` (merge, no conflict, on top of B50); compare-bin vs `8f0a4a3` 2388/0, 852/0 + exactly the 12 retired-row emits, 336/0; rc scan over hvcc `tests/pd/**` 14 changes, all 15 -> 0 and predicted; 6 named targets MATCH 7/7 + ARM; judge j21 (two instances at one depth + a deeper one, text vs x order) and j22 (`$1` labels, symbol and number args) MATCH first run.
- **The cyclone signal suite (second half) + B65 (a) — DONE cycle 57** (cycle 57 ruling): the cyclone trigonometric / hyperbolic ops as
  `nobuiltin` libm calls (hvcc's HV_SIMD_NONE calls the same libm functions, HvUtils.h), `__bitsafe~f` after asin / acos / acosh / atanh,
  `atan2~` / `poltocar~` / `cartopol~` as hvcc's generated C; pd2hv's `var` for a control-only cyclone comparison inlet. 12 of 13 non-skipped
  `tests/test_signal_cyclone.py` vectors MATCH 7/7 + ARM (test_bitsafe = `expr~`, Phase 5); no libm bar needed; j38, judge j40 / j41 MATCH.
- **B66 — DONE cycle 61** (cycle 61 ruling): `adc~` lowered on the host-owned ctx ABI only for a patch that has it
  (`pdlang_process_in(ctx, in, out, n)` + `pdlang_num_inputs()`, STATE-ABI "Audio input"; every other patch byte-identical, compare-bin
  2388/0); `param_vectors.py` feeds one shared f32 input (exact dyadic values, written once, read bit-for-bit by pdlang, hvcc native and
  emcc). OwlProgram `witch-template.pd` and `template.pd` full run rows MATCH (trace, descriptor, aN / aW inf); p61a / c / d / e, judge
  j48b / j49 MATCH first run. Leftovers → B73; judge j48 (`adc~` in a signal sub-patch) → B72.
- **B69 — DONE cycle 60** (cycle 60 ruling): (a) a signal-coupled patch whose run-time control (`metro`, `del`, ...) reaches only the
  cycle-59 targets takes the run-time queue path without a host parameter (j44 audio MATCH, aN / aW inf; judge j46b MATCH); (b) every hvcc
  ControlBinop / ControlUnop on the run-time queue as HvControlBinop.c / HvControlUnop.c (libm `nobuiltin`, exact intrinsics, D-OP1; no libm
  bar needed): p60b-e, judge j47 (negative k, fractional negatives, `wrap` / `pow` / `div`) MATCH first run. q46_r05 retired; witch-template's
  only blocker = `adc~`. Leftovers → B70, B71.
- **B67 (= B60 step 4) + B65 (e) — DONE cycle 59** (cycle 59 ruling): pd2hv's `var` at a vanilla signal binop inlet fed only by control,
  hv2ir's `fc` (a one-arg binop's control right inlet = a var with k = the arg), the arg-less `+~` / `-~` k = 0 identity; the run-time queue
  writes per-target ctx cells (the var's value; `osc~`'s i32 phase increment from the run-time sr, phase kept) that the HV_SIMD_NONE
  per-sample loop reads after that sample's due messages; run-time `pow` (libm `powf`, D-OP1, for `mtof`). NEW audio columns in
  `param_vectors.py` (aN / aW = snr_cluster vs hvcc native gcc / emcc, aG = hand-written spot golden). **OwlProgram `HeavyTest.pd` (verbatim)
  is a full run row and MATCHES**: send-hook + `print` trace line-exact and audio inf dB native + wasm. p59a-e, judge j44b / j45 MATCH;
  r57_03, r58_01, q46_r06 retired. witch-template blockers: run-time `mod`, `sin`, then `adc~` (B69, B66).
- **B60 step 3 (host parameters: `@hv_param` receives + sends, the fork's `@owl` spellings) — DONE cycle 58** (cycle 58 ruling):
  pd2hv's `@hv_param [min max default type]` / `@hv_event` / `@raw` / deprecated `@owl` (`parse_pd_raw_args`) rules, hv2ir's
  unconnected-extern removal / name rule / grouping, the capital check; an extern receive = a host receiver via `pdlang_send_message`
  (1..=4 floats, or a bang for `@hv_event`), an extern send = `pdlang_host_send` before the bus receivers; no default sent at init, no
  clamping (as hvcc); descriptor `pdlang_param_info` = hvcc's metadata on every probe + HeavyTest.pd + witch-template.pd. NEW
  `harness/param_vectors.py` oracle (mainline hvcc native + emcc driven by the same host sends), folded as `ci/run.sh paramvec` / a
  leg of `full` (11 rows). p58a-f + judge j42 / j43 MATCH 11/11; test_extern_names_capitals stays an expect row (hvcc rejects it).
  Both OWL patches still refused: a parameter coupled to the signal graph (B67, DONE cycle 59).

## Done / scheduled, cycle 71 and earlier (auditor, 2026-11-01)

- **B-OP5 step 4 (queue → `lop~` / `hip~` cutoff, `osc~` phase, next census blockers) — DONE cycle 68** (cycle 68 ruling, `w1-fm4`):
  Rule D run-time `lop~` / `hip~` cutoff (libs/pd f32 chain), Rule E constant `osc~` phase (signal-rate + k-rate), Rule F unfed unnamed
  `tgl` (inert); p68a-f + r60_01 + judge j68a / j68b inf, n68 / jn68 rejected; r60_01 retired. Leftovers → B70: a run-time phase VALUE into
  `osc~` (r59_01), `phasor~`'s phase inlet, a lop~ / hip~ cutoff on a non-parameter queue route. Still 0 of 5.
- **B-OP5 step 5 (`pipe` 8-slot bound, `vcf~`, queue-size limit) — DONE cycle 69 for `vcf~`** (cycle 69 ruling, `w1-fm5`): `vcf~` as
  libs/pd vcf~.pd (static + host-parameter `q` on the queue), `vd~` / `delread4~` extra args ignored; p69a-d + judge j69a inf, n69 / jn69
  rejected. II's `pipe` bound NOT proved (reason measured: hvcc aborts on a 9th message, no NDEBUG) and I's size bound NOT lifted (55 643
  statements; wasm emit > 900 s) → B77. Judge j69b: a `q` from a `delay` → msg route into `vcf~` is refused (hvcc compiles it) → B70.
  Still 0 of 5.
- **B-OP5 step 6 (III's nested two-`snapshot~` signal order, then III's next blocker) — DONE cycle 70** (cycle 70 ruling, `w1-fm6`):
  Rule G (queue snapshot~s in nested graphs in hvcc's per-graph order, control outlets as leaves; it also FIXED a pre-existing wrong
  order on master for a sub-patch with snapshot~s and no `outlet~`), Rule H (a signal-fed `phasor~` on the queue), Rule I (a `vcf~` q on any
  control route, judge j69b); the harness maps an abstraction's unique `noise~` / `random` seed. **FascinationMachine III PARITY MATCH**
  (aN / aW inf, 179 200 samples; judge reproduced). Judge j70a (3-way order) / j70b PASS inf, jn70 rejected. 1 of 5.
- **B-OP5 step 7 (gate III, benchmark III, V's `s~` in a signal sub-patch) — DONE cycle 71** (cycle 71 ruling, `w1-fm7`): `full` fails
  on a III regression (18 s leg); III bench 1.10x (judge) / 1.11x (worker) slower than hvcc -O2, ARM `.text` 3.14x (B80); s~ / r~ in a sub
  in hvcc's remap order (p71f-h + judge j71c inf, n71b rejected), other shapes refused with their cause. V not rendered (2 later blockers).
- **B-OP6 batch 1 (form tables + probes: `osc~` `phasor~` `*~` `+~` `lop~` `line~` `delay` `metro` `float`) — DONE cycle 70**
  (cycle 70 ruling, `w2-forms1`): 150 forms (`docs/FORMS.md`, `harness/forms/`): 107 lowered + MATCH, 32 refused, 1 MISMATCH (del18 → B79),
  9 hvcc rejects, 1 not run; no object qualifies for Parser `full`. Refused forms parked as B78. The item stays Open for later batches.
- **B-OP6 batch 2 (`pack` `unpack` `route` `select` `trigger` `moses` `spigot` `line`) + a forms gate runner — DONE cycle 71** (cycle 71
  ruling, `w2-forms2`): 144 forms, 124 MATCH, 7 refused (→ B78, was B81), 0 MISMATCH, 13 hvcc rejects (judge reproduced phase A: 13 / 131 / 131);
  Parser `full` for `unpack` `route` `select` `spigot` `line`; `harness/forms/gate.py` wired into `full` by the judge (233 rows incl. del18).
- **B79 — `symbol stop` into `delay` does not stop it (a WRONG OUTPUT) — DONE cycle 71** (cycle 71 ruling, `w1-fm7`): `control::switchcase_key`
  in the static and timed paths; del18 MATCH (judge: 17 delay form rows PASS), a lone `symbol` into `delay` refused (hvcc asserts); switchcase
  audit (metro, sel PASS; route symbol refused, no wrong output). Judge j71a (comma order) / j71b (metro-fed `del`) PASS, jn71 rejected.

## Done / scheduled, cycle 81 and earlier (auditor, 2026-11-02)

- **B-OP5 step 8 (V: `delread~` delay-time messages, `@hv __random` on the queue) — DONE cycle 72** (cycle 72 ruling, `w1-fm8`): a signal
  edge into `delread~` inlet 0 dropped as hvcc drops it (p72a-c + judge j72c inf, n72b rejected); `__random` already lowered (hvcc's seeds);
  **V PARITY MATCH** (aN / aW inf, 204 800 samples), gated in `full` with its events; BF-10 / BF-11 for print-only successors (B86 rest).
- **B-OP5 step 9 (IV: root `graph` sub-canvases holding `#X array` tables) — DONE cycle 73** (cycle 73 ruling, `w1-fm9`): root array
  graphs with a user abstraction + a read-only `tabread` on the run-time queue; IV PARITY MATCH, gated in `full`; leftovers → B88.
- **B-OP5 step 10 (B77 (b): I's queue dispatch program size) — DONE cycle 74** (cycle 74 ruling, `w1-fm10`): shared outlined dispatch
  bodies; I PARITY MATCH, gated; I 0.91x, III / IV ARM `.text` 1.47x / 1.20x.
- **B-OP5 step 11 (B77 (a) + B82: `pipe` pending-slot proof, II) — DONE cycle 75** (cycle 75 ruling, `w1-fm11`): Rules P / R; II's
  pipe #1 proven; pipe #2 needs a host-range assumption (hvcc aborts out of range) -> ESCALATE E1; still 4 of 5.
- **B-OP5 step 12 (II under the declared host-parameter range, default-off switch; measurement for E1) — DONE cycle 76** (cycle 76
  ruling, `w1-fm12`): Rule I behind `PDLANG_ASSUME_PARAM_RANGE`, emits unchanged both modes, II still refused (needs T1 / T2 / T3).
- **B-OP5 step 13 (T1 restartable `del` feeder + T2 `timer` elapsed-time bound behind the switch, II) — DONE cycle 77** (cycle 77
  ruling, `w1-fm13`): Rule T, sr >= 8 kHz, p77a / p77b MATCH ON, emits unchanged both modes; II refused (d7 0-sample bursts -> T4).
- **B-OP5 step 14 (T4: a per-burst counting bound for II's pipe #2, behind the switch) — DONE cycle 78** (cycle 78 ruling, `w1-fm14`):
  T4 bound 7 on II's pipe #2; II PARITY MATCH inf / inf with the switch ON (3 event files, w1; judge reproduced one); OFF byte-identical.
- **B-OP5 step 15 (E1 answer A: declared ranges ON by default, repeated-abstraction seed mapping, gate II) — DONE cycle 79** (cycle 79
  ruling, `w1-fm15`): II compiles by default and matches hvcc (aN = aW = inf, swapped seeds 16.6 dB), gated in `full`.
- **B-OP5 — FascinationMachine I..V (operator, 2026-10-30, was High priority) — DONE cycle 79.** All 5 patches compile for native, wasm
  and ARM, match hvcc native + emcc with their parameter events, are gated in `ci/run.sh full` (fm gate) and benchmarked
  (BENCH-HISTORY: I 0.91, II 1.80, III 1.10, IV 1.15, V 0.76 pdlang / hvcc). Steps 1-15, cycles 65-79 (rulings). Leftovers: B77
  (proof conservatism), B80 (speed / size). Corpus `../owl-patch-repos/FascinationMachine` @ `786c347`, read-only.
- **B-OP6 batch 3 (`int` `change` `swap` `clip` `pipe` `timer` `sig~` `hip~`) — DONE cycle 72** (cycle 72 ruling, `w2-forms3`): 134 forms,
  106 MATCH, 24 refused (→ B82-B84, B78, was B85), 0 MISMATCH, 4 hvcc rejects; no object `full`; `gate.py` extended (sig 87, ctl 251 + test_print; judge
  reproduced in `full`). BF-10 / BF-11 (`w1-fm8`): tr06-08 / tr16 / pk16 MATCH, rest of batch 2 unchanged (139).
- **B-OP6 batch 4 (`random` `send`/`s` `receive`/`r` `symbol` `bang` `print` `mtof` `noise~`) — DONE cycle 73** (cycle 73 ruling,
  `w2-forms4`): 120 forms, 88 MATCH, 29 refused, 0 MISMATCH, 3 hvcc rejects; `bang`, `print` Parser `full`; refused → B78 (was B87).
- **B-OP6 batch 5 (control binops `+` `-` `*` `/` `div` `mod` `%` `pow`) — DONE cycle 74** (cycle 74 ruling, `w2-forms5`): 226 forms,
  205 MATCH / 16 refused / 0 MISMATCH; 0 objects `full` (creation-arg forms only, B78 BF-5 / BF-7).
- **B-OP6 batch 6 (`>` `<` `>=` `<=` `==` `!=` `min` `max`) — DONE cycle 75** (cycle 75 ruling, `w2-forms6`): 240 forms, 196 MATCH /
  24 refused / 0 MISMATCH / 16 hvcc rejects / 4 not run (szero); 0 objects `full` (B78 BF-5 / BF-7 / BF-19).
- **B-OP6 batch 7 (`atan2` `&` `|` `&&` `||` `<<` `>>`) — DONE cycle 76** (cycle 76 ruling, `w2-forms7`): 232 forms, 189 MATCH / 28
  refused / 0 MISMATCH / 12 hvcc rejects / 3 not run (float -> int UB, hvcc native != emcc); 0 `full`; refused -> B78.
- **B-OP6 batch 9 (`ftom` `dbtopow` `dbtorms` `powtodb` `rmstodb` `makenote` `stripnote`) — DONE cycle 78** (cycle 78 ruling,
  `w2-forms9`): 204 forms, 162 MATCH / 34 refused / **0 MISMATCH** / 8 hvcc rejects; 100 `libm` rows, every lowered one line-exact.
- **B-OP6 batch 10 (signal arithmetic `-~` `/~` `max~` `min~` `clip~` `wrap~` `abs~` `sqrt~`) — DONE cycle 79** (cycle 79 ruling,
  `w2-forms10`): 219 forms, 133 MATCH, 62 refused, 0 MISMATCH, 24 hvcc rejects; 0 objects `full` (BF-2 + BF-5 alone would take
  `-~` `/~` `max~` `min~` there); refused -> B78 BF-2 / BF-5 / BF-22 / BF-23.
- **B-AUD1 (split `control.rs` / `slice0.rs` into modules, a pure move) — DONE cycle 80** (cycle 80 ruling, `w1-aud1`): 20 + 14
  modules, compare-bin 0 on three corpora (default and opt-out), test list 489 = 489, map in `docs/DESIGN-modules.md`.
- **B78 BF-5 + BF-7 + BF-19 + BF-20 (control binops + comparisons to Parser `full`) — DONE cycle 81** (cycle 81 ruling,
  `w1-ctlbin`): 51 forms + 3 corpus-errors rows gated; `+ * / mod % pow > < >= <= == != && ||` `full`; leftovers in B78.
- **B-OP6 batch 12 (signal filters `bp~` `biquad~` `rpole~` `rzero~` `rzero_rev~` `cpole~` `czero~` `czero_rev~`) — DONE cycle 81**
  (cycle 81 ruling, `w2-forms12`): 156 forms, 100 MATCH, 34 refused, 14 MISMATCH (bp14 wrong output -> B90; 13 ARM-check-only ->
  B89 (b)), 8 hvcc rejects; 0 objects `full`; refused -> B78 BF-24 / BF-25, B13.

## Done / scheduled, cycle 95 and earlier (auditor, 2026-11-05)

- **B-OP7 (i) `delwrite~` fan-in + B70 `phasor~` / `clip~` control edges — DONE cycle 95** (`w2-delfan`, `w1-ctlsig`): fan-in summed
  in hvcc's cascade order (16 rows), cascades retried when a writer has fan-in; `phasor~` inlets 0 / 1 from any queue route, `clip~`
  thresholds (12 rows). Library MATCH 20 + 8 -> 23 + 8 (ACID_Groovebox, PhaseClocks, messydelay), 0 MISMATCH; judge probes j95a-b inf.
- **B102 (WRONG OUTPUT: host message to a receive with an in-patch sender dropped) — DONE cycle 94** (`w1-hostall`): such a receive is
  a host receiver on the run-time queue (hvcc's hash, timestamp, order); where the plan cannot take it, `pdlang_send_message` returns 0
  and the compiler warns (limits -> B63 (b), `;` senders -> B39). j93e and judge probes j94a-c MATCH hvcc native + emcc.
- **B-OP7 (g) driver output buffers + (h) `adc~` in the host-parameter flow — DONE cycle 94** (`w2-outbuf`, `w1-hostall`): both param
  drivers clear every output channel of every block (plib's subnormal flush retired); `adc~` host-parameter patches lower; library
  MATCH 15 + 7 -> 20 + 8, 0 MISMATCH; `full` gates the 28.
- **B90 (bp~ list into fc, wrong output) + B78 BF-24 — DONE cycle 82** (cycle 82 ruling, `w1-bp`): bp~ / hip~ fc lists lowered as
  hvcc's cBinop_k (element 1 = the operand of that message only); lop~ fc / vcf~ q lists refused (hvcc stores k); 16 wrong outputs on
  master closed (bp~ hip~ vcf~ lop~, static / metro / host-parameter / host-list routes); BF-24 for rpole~ rzero~ rzero_rev~ bp~ inlet 0
  (8 rows) -> 3 objects `full`. Leftover = B91. Evidence `harness/evidence/bp-cycle82/`, judge `harness/evidence/judge-probes-cycle82/`.
- **B-OP6 batch 13 (`vcf~` `samphold~` `delwrite~` `delread~` `delread4~` `vd~` `s~`/`r~` `throw~`/`catch~`) — DONE cycle 82**
  (cycle 82 ruling, `w2-forms13`): 151 forms, 88 MATCH / 41 refused / 0 MISMATCH / 22 hvcc rejects; forms gate sig +88. No `full`.
- **B91 (lop~ cutoff / vcf~ q lists, the host-list gap) — DONE cycle 83** (cycle 83 ruling, `w1-lists`): lop~ hz2rad's stored k cell
  (initialised in `pdlang_init`), vcf~ q's per-message threshold (hvcc's unused-inlet pruning, HeavyGraph.py:437); static / metro /
  host-parameter / host-list routes; 2..4-float host targets compiled again (p82_loph PASS); a metro / delayed float into lop~ / hip~
  now lowers; 3 corpus-errors rows retired. The param / host-list rows (`lists-cycle83/param/run_param83.sh`) are NOT in a gate leg.
- **B78 BF-2 + BF-5 for `-~` `/~` `max~` `min~` — DONE cycle 83** (`w1-lists`): 27 batch-10 rows MATCH, the four Parser `full`.
  `+~` `*~` `pow~` still open (B78).
- **B-OP6 batch 14 (`snapshot~` `env~` `threshold~` `adc~` `dac~` `tabread` `tabwrite` `table`) — DONE cycle 83** (`w2-forms14`):
  172 forms, 114 MATCH / 29 refused / 4 MISMATCH (-> B92, B93, B94) / 24 hvcc rejects / 1 not run; `adc~` Parser `full`; forms gate
  sig +7, ctl +96, par +11.
- **B92 (several `dac~`, wrong output) — DONE cycle 84** (cycle 84 ruling, `w1-dac`): every connected dac~ inlet adds into the shared
  output buffer in hvcc's signal order (>= 3 adds ordered by the per-graph model, refused when unproved); 12 sig rows inf
  (`sweep-rows-b92.txt`), 2 ctx rows; 3 new refusals. Leftovers in B78 (da05, sameleaf).
- **B93 (threshold~ last-sample bang) — DONE cycle 84** (`w1-dac`): held in `thr_pend` / `thr_pts` (STATE-ABI 4ql / 4qm) and sent at
  the next call's start; f83_th06 PASS. Unprobed: the held bang beside a `list store send` deferred event.
- **B76 (e) (env~ ev18 / ev19) — DONE cycle 84** (`w1-dac`): a float into env~'s plain inlet~ dropped with a warning, an env~ with no
  input prints 0; env~ Parser `full`.
- **B-OP6 batch 15 (`tgl` `bng` `floatatom` `symbolatom` `nbx` `hsl` `vsl` `loadbang` `until`) — DONE cycle 84** (`w2-forms15`):
  141 forms, 89 MATCH / 41 refused / 1 MISMATCH (-> B95) / 9 hvcc rejects / 1 not run (un15, B96); no object `full`; ctl +89.
- **B95 (user `[r __hv_init]`, wrong output) + B58 loadbang priority args — DONE cycle 85** (cycle 85 ruling, `w1-init`): every
  `[r __hv_init]` becomes an init receiver ordered with the loadbangs by hvcc's rule (explicit int() of the arg text, else
  `depth*1000 - instance`); re-firing and unprovable shapes refused (6 rows); 40 gate rows; `loadbang` Parser `full`; `until <arg>`.
- **B-OP6 batch 16 (`list` subcommands, `hradio` `vradio` `knob` `bang~` `cnv`) — DONE cycle 85** (`w2-forms16`): 208 forms, 161 MATCH,
  27 refused, 0 MISMATCH, 18 hvcc rejects, 2 not run; `cnv` Parser `full` (`list length` every form); refused -> B78 BF-27 / BF-28, B97.
- **B78 BF-24 / BF-25 / BF-7 for `samphold~` `vd~` `delread4~` `vcf~` (batch 13 rows) — DONE cycle 86** (cycle 86 ruling, `w1-delay`):
  6 corpus-errors rows retired, 38 sig + 2 ctl rows gated (`sweep-rows-b78d.txt`, `ctlvec-rows-b78d.txt`); 3 objects `full`.
- **B-OP6 batch 17 (MIDI input objects) — DONE cycle 86** (`w2-forms17`): 234 forms, 193 MATCH, 18 refused, 8 MISMATCH (one cause,
  B98), 15 hvcc rejects; 0 `full`. 177 host-input rows gated by the NEW forms-gate `midi` leg (judge 86).
- **B98 (wrong output) + B78 BF-29 + B39 (MIDI `bang \;` remote sends) — DONE cycle 87** (cycle 87 ruling, `w1-midirecv`): every
  `[r __hv_<midi>]` is a host receiver; batch 17 219 MATCH / 0 refused / 0 MISMATCH / 15 hvcc rejects; rows
  `harness/forms/midivec-rows-b98.txt` + `ctlvec-rows-b98.txt` gated; corpus-errors r54_02 retired, e87_sigc new. Left -> B99.
- **B-OP6 batch 18 (MIDI output objects) — DONE cycle 87** (`w2-forms18`): 224 forms, 153 MATCH, 61 refused, 0 MISMATCH, 9 hvcc
  rejects, 1 not run; 0 objects `full`; 153 rows in the forms gate's midi leg. Proposals -> B78 (`harness/forms/B78.md`), B83, B99.
- **B99 (b) (MIDI host I/O beside a signal path) — DONE cycle 88** (cycle 88 ruling, `w1-midisig`): a coupled MIDI patch takes the
  host-parameter path's coupling and signal cells (`plan.rs` `midi_signal_plan`); r54_01, e87_sigc, r55_02 retired; 16 rows
  `harness/forms/midivec-rows-b99.txt` gated (forms midi leg).
- **B-OP6 batch 19 (cyclone comparison / bitwise signal objects) — DONE cycle 88** (`w2-forms19`): 366 forms, 233 MATCH, 84 refused,
  0 MISMATCH, 34 hvcc rejects (pdlang accepts 4: B84 (f)), 15 `ub` not run; 0 objects `full`; refused -> B78 (BF-2 / 5 / 7 / 24 / 25,
  NEW BF-31). Sig rows `harness/forms/sweep-rows19.txt` gated.
- **B-OP1 step 1 (reference cache for the sweep and control routes) — DONE cycle 89** (`w1-refcache`; HIGH priority, stays
  under High priority until param / midi / fm are covered): `harness/refcache.py`, on / off / verify; `full` warm 839 s vs 2723 s off;
  judge `verify` 5434 / 0 mismatches.
- **B99 (a) + (c) (`midiout`, a user out-extern list) — DONE cycle 89** (`w2-midiout`): 20 batch-18 `midiout` forms + 6 list forms
  MATCH (`harness/forms/midivec-rows-b99a.txt`, gated); mo06 mo11 mo16 + 5 one-float forms refused with true texts (`e89_*`).
- **B-OP1 (cached hvcc reference store) — DONE cycle 90** (step 2, `w1-refcache2`: param / midi / fm routes, `build_index >= 1` never
  cached, `gc` with a dry run; `full` 2485 s off -> 2459 s cold -> 492 s warm, verify 6074 / 0 mismatches; judge 90 verify `full` 2759
  verified, 0 mismatches). Housekeeping left: B100.
- **B78 BF-5 + BF-31 + BF-2 for the six cyclone comparisons — DONE cycle 90** (`w2-cyccmp`): 60 / 60 batch-19 forms + 15 own + 5 judge
  probes MATCH inf; the six reach Parser `full`.
- **B78 BF-7 + BF-24 / 25 for the four cyclone bitwise objects — DONE cycle 91** (`w1-cycbit`): 24 / 24 batch-19 forms + 16 own + 4
  judge probes MATCH; an argument is unused, an unconnected inlet is hvcc's ZERO buffer; r56_01 retired (B65 (b)). The 15 `ub` rows
  stay not run (B65 (d)).
- **B89 (ARM `vfma.f32` count after codegen) — DONE cycle 91** (`w2-vfma`): the ARM leg counts the `llvm.fma.f32` left after
  `opt early-cse,instsimplify,dce`, minus `fma(x, +-1, y)`; 16 rows pass (cs18 cs19, 13 czero~ / czero_rev~, j86b), corpus sweep equal
  to master, 22 self-tests in `quick` (`harness/test_sweep_fma.py`).
- **B78 BF-2 + BF-5 for `+~` `*~` (7 batch-1 forms) + B84 (f) — DONE cycle 92** (`w1-binop`): 7 / 7 forms + 27 own + 3 judge probes
  MATCH, `+~` `*~` Parser `full`; ba29 bo29 bx29 bn23 refused like hv2ir. Also fixed two wrong outputs on master (`*~ 0` deletion, B101).
- **B-OP7 step 1 (report-only `ci/run.sh plib`, fresh baseline) — DONE cycle 92** (`w2-plib`): 70 / 70 accounted for, M1 share D106.
- **B-OP7 (b) `plib-gate` + (c) host `r` receive — DONE cycle 93** (`w2-plibgate`, `w1-hostr`): a plain `r` nothing sends to is a host
  receiver on the ctx ABI's queue (a bang, 1-4 floats); library MATCH 4 + 7 -> 15 + 7, 0 MISMATCH; `full` gates the 22.