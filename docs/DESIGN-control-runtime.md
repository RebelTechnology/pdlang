# DESIGN — runtime control: `print`, hvcc's message queue, and the `tests/pd/control` vectors

Every claim below is either a file:line quote from mainline
hvcc (`../owl-hvcc-migration/upstream/hvcc/`, paths relative to `hvcc/generators/ir2c/` unless stated) or a
number measured by `tests/tools/control_vectors.py`. "S/T/V/X" are the inventory classes defined in `tests/tools/control_vectors.py`.

## 0. What the oracle measured (hvcc side only)

`tests/tools/control_vectors.py` (run by hand; the `ci/run.sh ctlvec` tier that ran it is deleted, its vectors the
`-hvcc` rows of `tests/cases/ctlvec.mk`) runs every `self._test_control_patch*` call of hvcc's `tests/test_control.py` (108 calls,
108 methods) the way `tests/framework/base_control.py` + `base_test.py` do: `hvcc.compile_dataflow`, the
notification rules of `_run_hvcc`, the template main `tests/src/test_control.c` (48000 Hz, `BLOCK_SIZE 1024`,
`num_iterations` × `hv_processInline`, a print hook printing `[@ %.3f] %s: %s`), the template Makefile flags,
the 4 x86 SIMD flavours (`HV_SIMD_NONE`, `_SSE`, `_SSE_FMA`, `_AVX`), stdout vs `<stem>.golden.txt`.

Result (gcc 13.3 and, separately, clang 23.1.4 — identical outcome):

| status | rows | which |
|---|---|---|
| MATCH (all 4 flavours) | 98 | |
| expect-error ok | 5 | extern_names_capitals, pack_wrong_args (reported as enum alias `ERROR_TRIGGER_ABFS` = 2003 = `ERROR_PACK_FLOAT_ARGUMENTS`), tabread_no_args, top_level_lets, trigger_invalid_args |
| expect-warning ok | 1 | empty_message |
| skipped | 1 | select (`@unittest.skip("currently does not support right inlet")`) |
| DIFF | 1 | inlet: NONE matches, SSE / SSE_FMA / AVX do not (§2.4) |
| run-error | 2 | array_long, threshold: NONE + SSE match, SSE_FMA + AVX SIGSEGV (§2.5) |

So **hvcc itself fails 3 of its own control tests on this x86 host** in the SIMD builds its own framework
runs. Every one of them MATCHES in `HV_SIMD_NONE`, the flavour the goldens were evidently produced with and
the one pdlang's control lowering models (DESIGN-control §6: `HV_N_SIMD = 1`). pdlang's control oracle should
therefore compare against the golden AND against hvcc's `HV_SIMD_NONE` stdout, never against an SSE/AVX run.

## 1. `print` — what hvcc emits, and the proposed pdlang ABI

### 1.1 hvcc, quoted

- `libs/pd/print.pd` (interpreters/pd2hv): `pd @hv_obj print \$1` with `@hv_arg \$1 label string print false` —
  the label defaults to `print`.
- `core/hv2ir/HLangPrint.py:41-43`: `print` reduces to the IR object `__print` (one inlet, no outlet).
- `ControlPrint.py:46-47`: its message handler is the single line
  `cPrint_onMessage(_c, m, "<label>");` — the label is a C string literal.
- `static/HvControlPrint.c:19-25`: `if (hv_getPrintHook(_c) != NULL) { char *s = msg_toString(m);
  hv_getPrintHook(_c)(_c, name, s, m); hv_free(s); }` — no hook, no work.
- `static/HvHeavy.h:54`: `typedef void (HvPrintHook_t) (HeavyContextInterface *context, const char *printName,
  const char *str, const HvMessage *msg);`
- `static/HvMessage.c:161-201` `msg_toString`: one token per element joined by ONE space, no trailing space:
  bang → `bang`; float → `"%g"` of the f32 element (promoted to double: 6 significant digits, `1e+06`, `-0`,
  `inf`, `nan` as glibc prints them); symbol → `"%s"`; hash → `"0x%X"`. (`static/HvUtils.h:130`
  `hv_snprintf` = `snprintf`.) A message box `symbol dog` is the 2-element message (`symbol`, `dog`), printed
  `symbol dog` (`test-print.golden.txt` line 3; generated C `msg_setSymbol(m, 0, "symbol"); msg_setSymbol(m, 1, "dog")`).
- The template hook (`tests/src/test_control.c:25-27`):
  `printf("[@ %.3f] %s: %s\n", hv_samplesToMilliseconds(c, hv_msg_getTimestamp(m)), name, s);`
  with `static/HeavyContext.hpp:38` `samplesToMilliseconds(n) = (float) (1000.0*n/sampleRate)` — the ms value
  is the MESSAGE's timestamp (not the dispatch time), computed in double, rounded to **float**, printed `%.3f`.

### 1.2 The pdlang `print` ABI

The module must not format text (no libc `snprintf` on Cortex-M, and `%g` is libc-dependent — a core-library
surface pdlang does not chase). It hands the host the atoms; the host formats.

```c
/* Emitted as an IMPORT (undefined symbol) ONLY by modules containing a `print`. */
typedef struct { uint32_t type; /* 0 bang, 1 float, 2 symbol */ float f; const char *s; } pdlang_atom;
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples,
                       const pdlang_atom *atoms, int32_t n);
```

- `ctx` = the pointer the host passed to `pdlang_init` / `pdlang_process` (the host maps it to its own state);
  `label` and symbol `s` are constant strings in the module's rodata; `ts_samples` is hvcc's `hv_uint32_t`
  message timestamp (the static schedule's `now` / dispatch `sts[]` value), so the host derives the ms itself.
- Called from `pdlang_init` for the loadbang instant (the root dispatch is applied in init — the hook is a
  link-time import, so it exists before init; no setter needed and `pdlang_init(ctx, sr)` keeps its signature)
  and from `pdlang_process` for a dispatch at sample `ts`, in exactly hvcc's dispatch order (§2).
- ABI: additive — a patch without `print` has no import and byte-identical IR.
- The oracle shim (new `tests/tools/pdlang_print_shim.c`) implements the hook with hvcc's exact text:
  `printf("[@ %.3f] %s: %s\n", (float)(1000.0*ts/sr), label, <atoms joined by ' ' with %g / %s / "bang">)`,
  and `tests/tools/control_vectors.py` grows a `--pdlang BIN` leg comparing pdlang's trace with the golden AND with
  hvcc's `HV_SIMD_NONE` stdout (both line-exact; the trace is text, so the SNR oracle does not apply — a
  print trace IS the observable, and hvcc's own framework compares it with `assertEqual`). Because both sides
  format with the SAME libc in the same shim/main, `%g` libc variance cancels; wasm (wasi-libc) and native
  (glibc) traces are each compared with an hvcc build on the same libc (the emcc oracle for wasm).

## 2. Runtime messages — hvcc's queue and scheduler, quoted

### 2.1 Two queues

- **Input (host → patch):** `static/HeavyContext.cpp:114-137` `sendMessageToReceiver`: timestamp =
  `blockStartTimestamp + (hv_uint32_t)(max(0, delayMs) * (sr / 1000.0))` (line 118-119), copied into a lock-protected
  ring buffer `inQueue` (lines 122-129). Drained only at the top of `process()`
  (`templates/Heavy_NAME.cpp:179-185`: `while (hLp_hasData(&inQueue)) scheduleMessageForReceiver(...)`).
- **Scheduler (`HvMessageQueue mq`):** every timed message: `hv_scheduleMessageForObject`
  (`static/HeavyContext.cpp:143-148` → `static/HvMessageQueue.c:82-122` `mq_addMessageByTimestamp`).

### 2.2 Ordering of equal timestamps: FIFO

`mq_addMessageByTimestamp` (`HvMessageQueue.c:90-116`): before head iff `ts < head.ts` (strict, line 90);
append iff `ts >= tail.ts` (line 96); otherwise insert before the first node whose successor has `ts' > ts`
(line 106, strict `<`). So a new message goes AFTER every queued message with the same timestamp: **FIFO among
equal timestamps, by insertion time** — the rule the static schedule follows for `del` chains ("ts, then parent
rank, then insertion rank").

### 2.3 Dispatch granularity: `HV_N_SIMD` samples, before the signal chunk

`templates/Heavy_NAME.cpp:211-220`: `nextBlock = blockStartTimestamp; for (n = 0; n < n4; n += HV_N_SIMD) {
nextBlock += HV_N_SIMD; while (mq_hasMessageBefore(&mq, nextBlock)) { node->sendMessage(...); mq_pop(&mq); } ...
process signal chunk }` with `HvMessageQueue.h:68-70` `mq_hasMessageBefore = head.ts < timestamp`. So every
message with `ts < n + HV_N_SIMD` runs before the signal chunk starting at sample `n`; propagation inside one
dispatch is synchronous and depth-first (generated `cMsg_*_sendMessage` calls). `HV_N_SIMD`
(`static/HvUtils.h:73-110`) = 1 (NONE), 4 (SSE, NEON), 8 (AVX). A control-only patch (`nodsp`,
`Heavy_NAME.cpp:254-263`) dispatches everything with `ts < blockStart + n` once per `process()` call.
Messages are therefore **sample-accurate in `HV_SIMD_NONE`** (and block-boundary-free); SIMD builds quantise the
message→signal interaction to 4/8 samples. The loadbang is a ts-0 message scheduled in the constructor
(`Heavy_NAME.cpp:66-68`, `scheduleMessageForReceiver(__hv_init, bang @ 0)`) and so runs in the FIRST
`process()` call, before sample 0.

### 2.4 Signal → control: `snapshot~` output time depends on `HV_N_SIMD` (the `test_inlet` DIFF)

`static/HvSignalSample.c:44`: `hv_uint32_t ts = (o->i + HV_N_SIMD) & ~HV_N_SIMD_MASK; // start of next block`.
`test-inlet.pd` bangs `snapshot~` at 5 ms = sample 240 → output at 241 (NONE, `[@ 5.021]` = golden), 244 (SSE,
`[@ 5.083]`), 248 (SSE_FMA / AVX, `[@ 5.167]`; `-mfma` implies AVX, so the SSE_FMA flavour IS an AVX build).
This is hvcc behaviour, not a harness defect: the golden encodes
`HV_N_SIMD = 1`.

### 2.5 The two SIGSEGVs (`test_array_long`, `test_threshold`, SSE_FMA + AVX)

Characterised, not chased (this is hvcc-side and pdlang does not reproduce it):
- `test-array_long` (a `dac~`): the template main allocates its output with `malloc` (glibc: 16-byte aligned);
  the AVX build stores with 32-byte aligned stores. Replacing that one `malloc` by `aligned_alloc(32, ...)` makes
  it exit 0 and MATCH its golden, an EMPTY trace (with `malloc` it exits 139,
  which upstream's `subprocess.check_output` turns into a failure) → a template-main alignment bug. The
  29 aligned AVX moves with a memory operand in the threshold binary are counted there too.
- `test-threshold`: still SIGSEGVs with the aligned main buffer; root cause UNKNOWN. An ASan build aborts
  earlier on hvcc's own `hv_malloc` = `aligned_alloc(32, n)` with `n` = `sizeof(MessageNode)` (40, not a multiple
  of 32) at `static/HvMessageQueue.c:40` (`static/HvUtils.h:180`) — a C11 contract violation glibc tolerates,
  recorded as a finding, not shown to be the crash.

## 3. Verdict for class S: the static schedule extends; no queue needed

Inventory (`tests/tools/control_vectors.py`'s INVENTORY): S = 50, T = 4, V = 5, X = 49 strictly by the class definitions. 39
of the 49 X rows are X only because of a GUI object (mostly a `bng` used as a click button between `loadbang` and
the test chain); hvcc lowers every GUI object as a `libs/pd` abstraction over plain message objects
(`libs/pd/bng.pd` etc.), so with GUI objects treated as message objects: **S = 75, T = 6, V = 13, X = 14**.

A class-S test is, by construction, loadbang-driven with every print at `[@ 0.000]` and no time/value-store/
table/signal object. Its print trace is a pure function of the patch (no sr dependence at ts 0, no host input),
so it is exactly the static `ControlPlan`'s root dispatch with one more `CtlOp`: `Print { label, atoms }` whose
atoms are compile-time constants once the values the chain computes are folded at compile time. S needs two
more things of that plan:
1. **Value computation** (`+ - * / max min mod div pow`, comparisons, `&& || & | << >>`, `f`/`i`, `sel`,
   `route`, `spigot`, `moses`, `change`, `swap`, `t f/a`, unops `abs sqrt exp log sin cos tan atan atan2 mtof
   ftom dbtopow ...`). For S these are folded AT COMPILE TIME (a constant-propagating interpreter of hvcc's C
   semantics: f32 ops in hvcc's order, `HvControlBinop.c` / `HvControlUnop.c` formulas, `{float}f` literals).
   This is the same "schedule = (patch) → event list" argument as DESIGN-control §3, so no queue. Its risk is
   libm (sin/exp/pow at compile time on the host libm vs hvcc's runtime libm) — the
   core-library rule: report a 1-ulp `%g`-invisible difference as-is (6 significant digits hide most).
2. **Symbols in messages** (`symbol dog`, `set`, selectors) — needed by `print` text only.

T (metro, pipe, timer, control `line`, `del` re-trigger) needs the queue semantics of §2 at RUNTIME (sr-dependent
timestamps, re-arming) — the static dispatch table handles finite `del` trees but not periodic re-arming; V
(`pack`/`unpack`/`list`/`value`/`symbol`) needs list/symbol atoms as runtime values; X needs tables / signal→control.

## 4. Dependency-ordered targets (pdlang side)

Ordered by the objects each adds beyond what pdlang lowers today (loadbang, msg, t a/b/f, del, line~, phasor~,
sig~, osc~, dac~); all are hvcc-MATCH rows:

| # | test | adds |
|---|---|---|
| 1 | test_width | `print` (default label), symbol atom `hello`, `, f N` width suffix (already parsed) |
| 2 | test_print | `print A`/`print B` labels, bare `t` (= `t b b`, `interpreters/pd2hv/PdTriggerObject.py:40-42`, with a warning), `t a`, `t f`, `symbol dog` message, bang print |
| 3 | test_trigger | the same objects as test_print, longer `t b b b b` (golden with `\r` line ends) |
| 4 | test_naked_dollar | `$1` + a literal `$` atom in a message box |
| 5 | test_empty_patch / test_hanging_binop | an empty trace; a no-`dac~` (nodsp) patch; unconnected `+` |
| 6 | test_loadbang | abstraction + `declare -path`; nested loadbang order ("deeper abstractions fire first") |
| 7 | test_declare / test_local_search | abstraction search paths |
| 8 | test_msg_remote_args | message `,` sequencing and `;` remote sends (`param 1` to a receiver) |
| 9 | test_add, test_subtract, test_multiply, test_divide | binops with right-inlet lists (`5 7`), cold inlets |
| 10 | test_send_receive, test_msg | internal `s`/`r` (no host), `send` |

### 4.1 `print` (targets 1–4)

Targets 1–4 are built: `print` with the section 1.2 ABI (`pdlang_host_print`).

### 4.2 Control binops and fan-out (targets 5 and 9)

Targets 5 and 9 are built: control fan-out in `#X connect` file order (section 6) and the control binops (section 7).

### 4.3 Messages, buses and control sub-patches (targets 8 and 10)

Targets 8 and 10 are built: message `,` / `;` (section 8), internal control buses (section 9) and control `pd`
sub-patches, flattened with their inlets / outlets by x position (`pdparse::parse_nested`).

### 4.4 The remaining binops and the unops

The comparison, bitwise and maths binops and the unops of section 10 are built.

## 8. Message `,` / `;`

`PdMessageObject.__init__`: `semi_split = obj_args[0].replace(r"\$", "$").split(r"\;")`, `[x for x in semi_split
if x]`; `local = [li.strip().split() for li in semi_split[0].split(r"\,") if len(li.strip()) > 0]`; remote =
`{receiver: l_split[0], message: l_split[1:]}` per later part. `PdParser.__create_send_recv`: `msg =
PdMessageObject("msg", [" ".join(remote["message"])])`, `send = PdSendObject("send", [remote["receiver"]])`, `for
conn in conns["0"]: g.add_parsed_connection(up_index, 0, msg_index, 0)`. `PdParser.get_pd_line`: a record ends at
`;` but not `\;` (pdparse `split_records`).

## 9. Control receiver order

`PdReceiveObject.to_hv`: "deeper receivers fire first. Receivers on the same level fire in the order of
instantiation" — `priority = parent_graph.get_depth() * 1000 - instance`; `HeavyGraph.group_control_receivers`:
`receivers.sort(key=lambda x: x.args["priority"], reverse=True)`, then each receiver's outlet connections are moved
to ONE grouped receiver in that order; `HIrSend` calls it synchronously (`cSend_*` → `cReceive_*`).

## 6. Control fan-out order

hvcc calls the receivers of one outlet in `#X connect` FILE order, depth-first:
- pd2hv `PdGraph.connect_objects` appends each connection (`self.__connections.append(c)`);
- hv2ir `HeavyLangObject.add_connection` appends to `outlet_connections[i]`; `replace_connection`
  ("Replaces connection c with connection list n_list, maintaining connection order") splices the
  replacement at the same index; `HeavyGraph.reduce` ("control connection order is maintained");
  a graph (abstraction) inlet is expanded in place by `HeavyGraph.get_ir_on_message`, which walks
  the inlet object's `outlet_connections` in order;
- ir2c emits one call per connection, in that order. Generated C (probe f1, loadbang ->
  `#X connect 0 0 3 0; 0 0 1 0; 0 0 2 0`):
  `cReceive_..._sendMessage { cMsg_hTb6QZOx(node 3); cMsg_4PrpWrFA(node 1); cMsg_N4NkugJL(node 2); }`
  and node 3's own fan-out `cPrint_onMessage(.. "Y"); (.. "X"); (.. "print");` = its connect order.
Proven by f1 (order ≠ object index ≠ reverse), f2 (one msg into hot-then-cold vs cold-then-hot),
f4 (fan-out through the `div` abstraction both ways), the signal row s1 (one msg into the SAME
`line~` twice; the swapped-connect variant fails sweep-neg at 0.30 dB) and the red negative n2.

## 7. Control binops

`HLangBinop.reduce`: a control connection on both inlets (`cc`) -> stateful `__add` etc.
(`cBinop_init(&o, {k}f)`, `cBinop_onMessage`); only the left (`c_`) -> constant `__add_k`
(`cBinop_k_onMessage(.., {k}f, ..)`); no left inlet or no outlet connection -> removed. `div` =
`libs/pd/div.pd` -> `@hv_obj __intdiv \$1` (always stateful, default k 1). Defaults
(`heavy.lang.json`): `+ - *` 0, `/` 1. (Not hvcc's: pd2hv passes `k = 0.0` for any binop without a creation arg, so `/` is 0
too; §10.) `HvControlBinop.c`, quoted:
`case 0: if (msg_isFloat(m, 0)) { if (msg_isFloat(m, 1)) o->k = msg_getFloat(m, 1); f = op(m[0], o->k); send }`,
`case 1: if (msg_isFloat(m, 0)) o->k = msg_getFloat(m, 0);`, the `_k` form
`f = msg_isFloat(m, 1) ? msg_getFloat(m, 1) : k` (used, not stored); ops `f + k`, `f - k`, `f * k`,
`(k != 0.0f) ? (f/k) : 0.0f`, `ik = (int) k; (ik != 0) ? (float) (((int) f) / ik) : 0.0f`.
Symbols and bangs are ignored on both inlets. pdlang folds these at compile time in f32
(`control::binop_eval`), at the loadbang instant only; results feed `print` and (free) the existing
signal message targets (`sig~`, `osc~`, `line~`, `phasor~`; row s2).

## 5. Unknowns (stated plainly)

- Fan-out order from one control outlet to several inlets: RESOLVED (§6, file order).
- Nested-abstraction loadbang order (test_loadbang's "deeper first"): golden says `abs` before `main`; the
  mechanism in hvcc (init order / receiver registration) is not read here.
- Why `test_threshold` crashes in AVX builds (§2.5).


## 10. Control binops (rest) and unops

pdlang folds every op at the loadbang instant in
f32 (`control::binop_eval`, `control::unop_eval`), on the host libm for the transcendental ones.

**Pd spelling → hvcc op.** pd2hv `PdBinopObject.__PD_HEAVY_DICT_PD` keeps the Pd name (`mod`, `%`, `max`, `min`, `&`, `&&`, `|`, `||`,
`==`, `!=`, `<`, `<=`, `>`, `>=`, `pow`, `>>`, `<<`); hv2ir `HLangBinop.__HEAVY_DICT` maps it to the stateful / `_k` IR pair (`mod` →
`__unimod` = `HV_BINOP_MOD_UNIPOLAR`, `%` → `__bimod` = `HV_BINOP_MOD_BIPOLAR`, `&` → `__and` (bitwise), `&&` → `__logand`, `|` →
`__or`, `||` → `__logor`, `>>` → `__shiftright`, `<<` → `__shiftleft`, …); `ControlBinop.__OPERATION_DICT` maps the IR name to the C
`BinopType`. `HLangBinop.reduce`: a control connection on both inlets → stateful `cBinop_onMessage`; left only → `cBinop_k_onMessage`
(a list's 2nd element is used, not stored) — the rule of section 7. `atan2` is `libs/pd/atan2.pd` = `@hv_obj __atan2` with both
abstraction inlets wired: always stateful, `cBinop_init(.., 1.0f)` (heavy.ir.json `__atan2` `y` default 1); its `\$1`-less body drops a
creation arg (pdlang refuses one). Unops are abstractions: `abs sin cos tan atan log sqrt` = `@hv_obj __<name>`; `exp` = `[min 87.3365]`
(a constant `__min_k`, so a list `x y` computes `fminf(x, y)`) → `__exp`; `wrap` = `__cast_f` → `[t a a]` → right `__floor` → `[-]`
inlet 1, left → `[-]` inlet 0 = `x - floorf(x)` (f32). `log2` / `log10` have no `libs/pd` file: only a `pd @hv_obj log2` sub-patch
(pd2hv `PdParser.py:302-320` returns a Heavy object of that type and ignores the canvas) → `HLangUnop` → `__log2` / `__log10`; pdparse
collapses exactly those two `@hv_obj` sub-patches to one object node `@hv_obj log2` (a name no `#X obj` record can spell). `bang` / `b`
= `@hv_obj __cast_b` (every message → bang). A bare-number object box `#X obj x y 1` is pd2hv's `__var` (`PdParser.py:541-547`,
`HvControlVar.c`): a bang outputs the stored float, a float is stored and the WHOLE message passed on, a right-inlet float is stored.

**No-arg `k` (finding).** pd2hv `validate_configuration` sets `k = 0.0` when a binop has no creation arg and `to_hv` passes it
explicitly, so heavy.lang.json's defaults (`/` 1, `mod`/`%` 1) are never used: a bare `[/]` is `cBinop_k_onMessage(_c, NULL,
HV_BINOP_DIVIDE, 0.0f, ..)` (generated C); pdlang's no-arg `k` is 0 too (`6 → [/]` prints 0, as hvcc does).

**C semantics, op for op (`HvControlBinop.c:24-61`, `HvControlUnop.c:19-51`).** `%`: `ik = (int) k; ik ? (float)((int) f % ik) : 0`.
`mod`: `k == 0.0f ? 0 : (float)((int) f % (int) k)`, then `f < 0 ? f + fabsf(k) : f` (so `-7 mod -2.5` = 1.5). `<<`/`>>`/`&`/`|` on
`(int)` casts; `<<` of a negative / overflowing int is two's complement (gcc's documented semantics, clang/emcc emit the same `shl`),
`>>` arithmetic. Comparisons `(f OP k) ? 1 : 0`; `&&` `(f == 0 || k == 0) ? 0 : 1`; `||` `(f == 0 && k == 0) ? 0 : 1`. `max`/`min` =
`fmaxf`/`fminf`. `pow`: `f > 0 ? powf(f, k) : 0` (a negative base gives 0). `atan2`: `(f == 0 && k == 0) ? 0 : atan2f(f, k)`. `sqrt`,
`log`: `f > 0 ? … : 0`; `log2` = `1.442695040888963f * logf(f)`, `log10` = `0.434294481903252f * logf(f)` (NOT `log2f`/`log10f`).
Every unop reads element 0 only and ignores a non-float.

**Refused (NEW diagnostics, 13 rows).** Undefined C: an out-of-range `(int)` cast, `(int) k == 0` under `mod` (hvcc tests only
`k == 0.0f`), INT_MIN `%` −1, a shift count outside 0..31 (x86/wasm mask it, ARM does not). libm-defined: `fmaxf`/`fminf` of a +0/−0
pair — measured: glibc `fmaxf(-0, 0)` = −0, wasi-libc and emcc = +0. NaN results
(sign is target-defined). Unop / `atan2` creation args (silently dropped by the abstraction). Unops and number objects reached from a
`del` dispatch (folded only at the loadbang instant). A number object with extra args, or fed a symbol (hvcc stores its hash).

**libm.** Compile-time folding uses the container's glibc (`sinf cosf tanf atanf expf logf powf atan2f`). All 27 vectors and the 4
probes print identically on glibc (pdlang + hvcc native) and on emcc's libm (hvcc wasm): no `%g`-visible libm difference was hit, so
nothing is characterised; it is NOT a claim that glibc and musl agree bit for bit on every input.

## 11. Value, routing and conversion objects

pdlang lowers each class the way pd2hv does and folds the result at the loadbang instant
(`control::expansion`, `control::expand_values`, `Sim::prim`).

**How pd2hv lowers them (and so pdlang).**
- Abstractions of `libs/pd/` — `int` (`i` = `[int \$1]`), `change`, `moses`, `spigot`, `swap`, `clip`, `mtof`, `ftom`, `dbtopow`,
  `dbtorms`, `powtodb`, `rmstodb`, and `f` / `float` (`@hv_obj __var \$1`) — are transcribed into `control.rs` object for object,
  with the files' own indices and `#X connect` lists; `\$k` takes the creation arg, else the `@hv_arg` default (`clip` 0 1, the rest
  0); an abstraction's inlets / outlets are ordered by x (pd2hv `PdGraph`; `clip`: x14 = 0, x61 = lower = 1, x104 = upper = 2). A
  `pd @hv_obj <t> args` sub-patch is the heavy object `<t>` (its canvas is ignored, e.g. `ftom`'s `__log2` with an inner loadbang).
- Python graphs: `select`/`sel` (PdSelectObject.to_hv) = inlet → `__switchcase cases` → per case `__cast_b` → outlet i; default →
  outlet N; `route` (PdRouteObject) the same with `slice 1 -1` (BOTH slice outlets → outlet i, so a bare `bar` into `route bar`
  outputs a bang); `unpack` (PdUnpackObject) = `slice i 1` per outlet, the inlet fanning out to slice N-1 FIRST ("reverse the
  iteration"); `pack` = one `__pack` (values: no args `[0, 0]`; a number; `f`/`float`, or `s`/`symbol` after the first, 0).
- A `bng` with an input = `libs/pd/bng.pd` = `@hv_obj __cast_b` (an input-less bng stays an inert source).
- Splicing keeps hv2ir's connection order: an outer connection into an abstraction inlet is replaced IN PLACE by that inlet's inner
  connections (in the abstraction's order); an inner connection into an outlet is replaced by that outlet's outer connections, in order.
  Consequence measured in the generated C: an inner binop whose cold inlet is wired to an abstraction inlet that has NO outer
  connection is hvcc's constant `cBinop_k_onMessage` (`clip`'s `min`/`max`, `moses`' `>=`), and the stateful `cBinop_onMessage`
  (a list's 2nd element is STORED) when it has one — section 7's rule applied to the spliced graph gives the same.

**Heavy primitives (C semantics, op for op).** `__var` (`HvControlVar.c:35-83`): bang → stored float; float → stored, the WHOLE
message passed on; inlet 1 float → stored. `__if` (`HvControlIf.c:24-41`): inlet 0 → outlet `k ? 1 : 0` (whole message); inlet 1
float → `k = f != 0.0f` (init `cIf_init(&o, float(k) != 0)`, so `-0` closes a spigot). `__switchcase` (generated
`cSwitchcase_*_onMessage`): `msgIndex = 1` when element 0 hashes to `"symbol"` (0x6D60E6E); `route` whose FIRST case is `float` wraps a
lone float as `float <f>` into case 0; then the first case whose hash equals `msg_getHash(m, msgIndex)` receives the ORIGINAL message,
else the default outlet. Hashes: bang 0xFFFFFFFF, a float its binary32 bits (so `-0` ≠ `0`), a symbol MurmurHash2
(`hv_string_to_hash`; case keys from `HeavyObject.get_hash`, a float case rounded f64 → f32 by `struct.pack('@f')`). `__slice i n`
(`HvControlSlice.c:25-44`): `i < len` → elements `i .. i + min(len - i, n > 0 ? n : ∞)` out of outlet 0, else a bang out of outlet 1.
`__pack` (`HvControlPack.c:39-67`): inlet 0 stores elements `min(N, len) - 1 .. 0` (a bang element is skipped) and sends all N;
inlet j stores element 0. `__floor` / `__ceil` = `floorf` / `ceilf` (`ceilf(-0.5)` = `-0`, printed `-0`).

**Behaviours this pins (each in a probe or unit test).** `swap` takes only element 0 of a list (`t b f`), a bang re-outputs both;
`change` routes `bang` (re-output) and `set <v>` (store, no output; a bare `set` is a bang into cold inlets, ignored), a list compares
element 0, `-0` vs `0` is no change; `int` = `f` → `t a a` → `[> 0]` (`_k`: a list's 2nd element is the threshold!) → `__if` →
floor / ceil; `select`/`route`'s right inlet does nothing (hvcc: "It will not do anything"; pdlang drops it into a sink; hvcc's
warning text is NOT printed by pdlang). These are hvcc mode's; the pd modes' `sel` / `route` right inlet, `[f]` on a list and a bang
into `unpack` follow Pd (below, "Three control boxes in the pd modes").

**Scope rule.** A value object is lowered only when its output is OBSERVED through `print`: every node reachable from it is a
control object and a `print` is among them, or it has no input at all (inert; hvcc removes it). One that can reach a signal object, or a
fed one reaching no print, keeps its diagnostic verbatim ("value computation is not modelled by the static loadbang
schedule", or "a loadbang / bng with an input"), so `herr35_h02_value_f` / `herr35_qe1_float_obj` keep passing and no signal patch
moves (compare-bin 2388/0). Signal-parity of value objects driving `line~` / `osc~` is not verified for the classes that stay
refused; it is measured for twenty-two, which are lifted:

- **Lifted: `f` / `float` / `i` / `int`, `sel` / `select` / `route` with float cases, `spigot`, `moses`, `clip`, `mtof`, `ftom`,
  `dbtopow`, `dbtorms`, `powtodb`, `rmstodb`, `change`, `swap`, `pack` / `unpack` with float slots, `list append` / `prepend` /
  `split` / `trim` / `length`, and, in the pd modes, `symbol`** (the one constant `SIGNAL_LIFTED_VALUE_CLASSES`, `desugar.rs`;
  the pd modes also model a named `value` / `v` and its `vcommon` on this build, section 47;
  in hvcc mode a `sel` / `select` / `route` with a symbol case or with no argument, a `pack` / `unpack` with a symbol or pointer
  slot (in the pd modes an `unpack` symbol slot is lifted: "Symbol atoms carried by the simulation" below; so is a `pack`
  one, section 106), and a `list` with
  a symbol creation argument or any creation argument, stay refused with their old text; the pd modes lift a symbol case and
  a `list append` / `prepend` with symbol arguments ("An abstraction's creation arguments" below) and keep the refusal of a
  `[list <symbol> ...]` whose symbol names no list function; in the pd modes a bare `sel` /
  `select` / `route` is `<class> 0` and a bare `unpack` is `unpack 0 0`, below). One of them whose output
  reaches a signal object (`sig~`, `osc~`, a `*~` / binop right inlet) is lowered on the static schedule in all
  three modes: the chain is folded at the loadbang instant like a control binop's, and the signal object takes the constants. A
  patch with a timing class (`del`, `metro`, ...) keeps the classes refused: the timed path is not lifted. A lifted object is
  lowered only while everything it reaches is lowered too (an `f` that reaches `list store` stays refused with its own old text, and a
  patch the schedule still refuses reports the refusal it gave before: the build runs once without the lift and, only if every
  route refused, once with it). A patch an earlier route builds keeps that route: an `f` into `line~` or `phasor~` is the run-time
  queue's (`c63_queue_entry`), not the static schedule's.
  In the pd modes a constant message whose selector is a symbol (`[-gain 0.5, -lo -0.25(`, or `[$1 $2(` given a list led
  by one) goes into a `sel` / `select` / `route` whose first case is a symbol (`pd_sym_case_switch`, `sim.rs`), at the top
  level or in an abstraction (a `[route $1]` given a symbol too): `route` is Pd's `route_anything` / `route_list` (a
  symbol case matches the selector and sends the rest, a list is matched by its type only), `select` takes a `symbol`
  message and posts `select: no method for '<sel>'` for another selector, an `f` the rejected message reaches posts
  `float: no method for '<sel>'`, and a routed float reaches signal objects as a lifted value does
  (`tests/cases/symroute.mk`). Such a message stays refused, with the old text, straight into a box with no method for it (a
  signal object: the message box's `symbol atom ...: symbols other than stop` text), out of `route`'s reject outlet into a
  signal object (`a list from route into a signal object ...`), from a `,` box whose parts the route can carry to an `osc~`
  phase inlet (`message boxes with , or ; ...`), into a box whose expansion holds a `route` (`change`'s `set`: the message
  box's text), and in hvcc mode.
  Measured against libpd (the pd modes, line-exact traces) and hvcc (hvcc mode, native and wasm): a bang outputs the stored value,
  a float stores and outputs, the right inlet stores without output (in the pd modes, as on the run-time queue, any message but a
  float or a one-float list there is Pd's `inlet: expected 'float'` post alone, its float inlet's `inlet_wrong`), the creation argument is the first output, `i` / `int`
  truncate toward zero, and `[f]` / `[+ 1]` counters, two messages into one box and `f` into `i` match. Two things differ and are
  modelled for the lifted objects only: Pd's `(int)` cast has no negative zero (`[i]` of `-0.5` outputs `0`; hvcc's `ceilf` outputs
  `-0`, which hvcc mode keeps), and a list or a symbol into one is refused with the old text (Pd outputs the first atom, hvcc the
  whole message: no row measures either). A lifted object reached from a scheduled `del` bang is folded at the dispatch in the
  pd modes (the dispatch rule below); in hvcc mode it gives `VALUE_DEL_REFUSAL` in the static build, and the patch is refused
  with its old text.
- **Control `line` (the pd modes).** The same lifted build also models, in libpd and pdlang mode, a control `line` with Pd's
  creation arguments (`line_new`: two floats at most) that the loadbang instant, `del` bangs and grain ticks feed, whatever it reaches (`Sim::pd_line_send`,
  `pdctlline.rs`, over the run-time queue's own `pd_line_value` / `pd_line_done` / `pd_line_go`; src/x_time.c 241-335): `line_float`
  (a jump outputs the float; a ramp outputs the value at the instant and arms `min(grain, ramp time)`, a grain `<= 0` becoming 20),
  `line_ft1`, the grain inlet, `line_stop`, `line_set` and Pd's `obj_list` (a list's second atom into the ramp time, its third into
  the grain). Each grain tick is a scheduled dispatch of the schedule (its `del_node` the line, its parent the instant that armed it),
  and its ops are what the tick's value does to the signal graph, so a ramp into a `*~` / `sig~` / `osc~` inlet is Pd's per-grain
  steps, in Pd time units at compile time; the last tick's re-arm is the queue's rounded-up f32 ms. The plan fires its dispatches
  in Pd's order (the dispatch rule below), and a tick folds what a `del` bang folds. The rule for a `del` bang into a line: it is modelled as a
  message at the loadbang instant is, at the bang's Pd time. Pd's order fires every tick before the bang first (a tick of the same
  time first only when its clock was set before the del's: `clock_set` inserts after every clock of the same time), so the line's
  pending tick is the one Pd's `clock_delay` (a ramp) or `clock_unset` (a jump, `stop`, `set`) cancels; a delayed start, a retarget
  mid-ramp, a second ramp after the first ends, `stop`, `set` and a jump all follow. A line's grain tick feeds a line (another, or
  its own through a clock) as a `del` bang does: with no ramp time since its last float the fed line jumps to the tick's value at
  the tick's time (Pd's `line_float` unsets its clock and outputs), with one it starts a ramp whose ticks are children of that tick,
  ordered with every other dispatch by Pd's order, and cancelled by the next tick that re-arms it. A `del` a tick reaches may be
  reached from other instants too (each tick restarting it, the loadbang, a del bang): its state passes from one to the next in
  Pd's order, and the instant that reached it last owns it, so a del re-armed by its own or another del's bangs alone stays
  refused ("a del reached from more than one scheduled instant ..."). What the dispatches do not fold stays refused at a tick (the
  dispatch rule's list below), and so does a message Pd has no method for (a bang, another symbol, `set` without a float:
  `LINE_MSG_REFUSAL`); each such patch reports its old text ("value computation is not modelled ..."). A tick's value fed back
  into its own line in the same instant (through a `[sel]` into a ramp message, whose first output reaches the `sel` again) is a
  message loop, refused with `SIM_LOOP_REFUSAL` in the lifted build (Pd posts "stack overflow"), and the patch reports its old
  text. A ramp whose ticks, with the plan's other dispatches, pass the schedule's 4096
  (`LINE_TICKS_REFUSAL`, next item) is refused with that text, which the public build reports in place of the old one.
  A patch an earlier route builds keeps it (`line -> print` and a `metro`-fed line are the queue's). hvcc mode keeps the refusal.
  Rows `tests/cases/linestatic.mk` and, for a line fed from a line's ticks, `tests/cases/linel.mk` (exact and line-exact in both
  pd modes); unit tests `desugar/linestatic_tests.rs`. Still refused
  on the static schedule: `vline~` (the queue's, `vline.rs`), and hvcc mode's `value` / `v` / `makefilename`, which hvcc rejects
  itself (`ERROR_UNKNOWN_OBJECT`).
- **Value computation a scheduled dispatch reaches (the pd modes): the dispatch rule.** The same lifted build folds, in libpd and
  pdlang mode, what a `del` bang or a control `line`'s grain tick reaches as the loadbang instant folds it, at the dispatch's time
  (`Sim::folds_at`): a control binop / unop, a value / routing / conversion object (`f` `int` `sel` `route` `spigot` `moses`
  `change` `swap` `pack` `unpack` `clip` `mtof` `ftom` `dbtopow` `dbtorms` `powtodb` `rmstodb`, the lifted classes above, and a
  named `value`), a `list` object, and a `,` message box. The plan fires its dispatches at compile time in Pd's order (time, the parent's rank, the insertion
  rank: `pd_order`'s key, `bmc_dispatches`), the order the run-time tables replay, so the state each object stores (an `f`'s value,
  a counter, a binop's operands, `pack`'s slots, `change`'s last value) carries from the loadbang instant through the dispatches as
  Pd's does: two dels of one time fire in the order they were armed (`clock_set` puts a clock after those already set for its
  time), and a del armed later for an earlier time fires first. What a dispatch sends on is a constant of that dispatch, so the
  codegen is the one a dispatch's `sig~` / `osc~` value or `print` already has. A `,` box whose parts reach a signal object counts
  only when each reaches a scalar input (a `sig~`, an `osc~` / `phasor~` frequency: the last part of an instant is the value the
  signal reads, Pd's `sig_tilde_float`); one into any other signal object (a `line~`'s jump and ramp) keeps `SEQ_REFUSAL`. Still
  refused at a dispatch in the pd modes, each with its text (a control send is routed there: section 95): a control `expr`
  (`EXPR_STATIC_ONLY`), an embedded `soundfiler read`, and a value class outside the lifted classes whose output reaches a signal object (`random`,
  `until`, ...: "value computation is not modelled ..."), and the patch reports the first build's text. hvcc mode keeps every del refusal
  (`VALUE_DEL_REFUSAL`, `LIST_DEL_REFUSAL`, `SEQ_REFUSAL`, the binop / unop / number-object texts). A patch an earlier route builds
  keeps it. Rows `tests/cases/deldval.mk` (exact and line-exact in both pd modes); unit tests `control/simdeldval_tests.rs` and the
  per-class `..._reached_from_a_del_dispatch_...` tests.
- **A `print` a scheduled dispatch reaches (the pd modes).** The same lifted build prints, in libpd and pdlang mode, a `print` that
  a `del` bang or a control `line`'s grain tick reaches (directly, or through what the dispatch folds: a `[t f f]`, a binop / unop
  at a tick): it is an op of the dispatch (`CtlOp::Print`), its atoms the dispatch's values, and it prints at the dispatch's time as
  Pd's print does (the queue's rule P): libpd mode the sample of its Pd time (`pd_print_ts`), pdlang mode the sample of its
  sample-clock time (`sclock_sample`), each computed at init into a cell of its own (`lower/rt.rs` `dispatch_print_ts`) and
  passed to the print hook by the dispatch's case of `emit_static_dispatch`. Every earlier build refuses it with its del text, so a
  patch another route takes keeps that route (a control-only `del -> print` is the timed path's, `line -> print` alone the
  queue's), and a patch the lifted build still refuses reports that text. hvcc mode keeps the refusal. Rows
  `tests/cases/lineprint.mk` (exact and line-exact in both pd modes); unit tests `control/tests.rs` `print_refusals`,
  `desugar/linestatic_tests.rs` `a_print_a_grain_tick_reaches_prints_each_ticks_value`.
- **Long control `line` ramps.** A ramp's grain ticks form a chain (each tick armed by the one before, as `line_tick`'s
  `clock_delay`), every tick one dispatch. A plan with a modelled line holds up to `MAX_LINE_DISPATCHES` = 4096 dispatches (its
  ticks and its `del` bangs together, cancelled ones included; `sim.rs`), a plan without one keeps `MAX_DISPATCHES` = 64. Nothing
  in the build is quadratic in the count at the default level: the compile-time firing (`bmc_dispatches`) and `pd_order` keep the
  eligible dispatches in a min-heap of Pd's key (time, the parent's rank, the insertion rank), each pushed when its parent fires,
  and a dispatch's Pd time is computed once (`Sim::disp_now`). libpd mode already took the order from two compile-time tables (Pd
  times, dispatch indices). pdlang mode (`sample-clock`) sorted at init by an unrolled selection, O(D^2) code; past 64 dispatches
  it now takes `ControlPlan::sclock_order`, the same sort at compile time (the sample-clock times are exact constants, so it does
  not depend on the sample rate), and an init loop (`pdlang_ctl_sc_init`, `lower/rt.rs` `sclock_table_init`) fills the state's
  `sts` (the start of the tick that holds each time, the unrolled path's arithmetic) and `ord` from two constant tables. A plan of
  at most 64 dispatches is built as before, so no earlier row's IR moves. In the pd modes the dispatches whose updates have one
  shape (the same update kinds into the same targets, only the constants differ: a ramp's grain ticks into one `osc~`, `sig~` or
  `line~`) share one case of the run-time dispatch switch (`lower/abi.rs` `emit_static_dispatch`; `lower/rt.rs` `group_shape`,
  `group_sets`). A set of at least `DISP_GROUP_MIN` = 8 such dispatches, consecutive or not (two ramps at once interleave their
  ticks), is one case, reached from the switch's default through two constant `[ndisp x i32]` tables (`ctl_grp_of`, the
  dispatch's set; `ctl_grp_row`, its row). The case loads the dispatch's constants (a frequency, a value, a ramp time, phase bits)
  from the set's constant tables (`ctl_grp<g>_c<c>`, one per constant) and computes the rate-dependent words (an `osc~`'s or
  `phasor~`'s increment, Pd's nticks) at dispatch time from the sample rate (in the ctx ABI a slot of its own, `ctl_grp_sr`), by
  the arithmetic init uses for a case of its own, so the output is the same bit for bit (`lower/rt/linetab_tests.rs`). A
  dispatch that prints keeps its own case (its print reports its own sample), and so does every hvcc-mode dispatch (at most 64;
  hvcc mode's IR does not move). Neither level's code grows with the ticks; `.rodata` grows by about 20 bytes a tick (24 at
  `-O0`, which keeps a single set's `ctl_grp_of` table). Release build, one run each, `.text` in bytes and the compile time, one switch case a tick (before) and the shared case (now); a ramp of `[0, 1 T(` into `[line 0 20] -> [sig~] ->
  [*~]` (`T/20` ticks; at the default level LLVM had already turned the cases' stores into a lookup table):

  | ticks | libpd before / now | pdlang before / now | libpd `-O0` before / now | pdlang `-O0` before / now |
  |---|---|---|---|---|
  | 500 | 1418 / 45 ms; 1450 / 34 ms | 2394 / 50 ms; 2442 / 41 ms | 6778 / 61 ms; 794 / 23 ms | 6922 / 62 ms; 954 / 24 ms |
  | 1000 | 1418 / 60 ms; 1450 / 34 ms | 2394 / 65 ms; 2442 / 42 ms | 12778 / 225 ms; 794 / 24 ms | 12922 / 221 ms; 954 / 24 ms |
  | 2000 | 1450 / 115 ms; 1498 / 38 ms | 2394 / 114 ms; 2554 / 43 ms | 24778 / 1304 ms; 794 / 26 ms | 24922 / 1303 ms; 954 / 26 ms |
  | 4000 | 1450 / 292 ms; 1498 / 43 ms | 2394 / 284 ms; 2554 / 47 ms | 48778 / 9409 ms; 794 / 29 ms | 48922 / 9398 ms; 954 / 30 ms |

  and a ramp of `[0, 1 T(` into `[line 0 1] -> [osc~]` (`T` ticks), whose increment words were init-time values, one ctx slot
  each loaded at `pdlang_process`'s entry, so the cases did not fold:

  | ticks | libpd before / now | pdlang before / now | libpd `-O0` before / now | pdlang `-O0` before / now |
  |---|---|---|---|---|
  | 500 | 76714 / 0.61 s; 1530 / 38 ms | 75930 / 0.63 s; 2250 / 41 ms | 79482 / 0.59 s; 970 / 26 ms | 87002 / 0.52 s; 1290 / 26 ms |
  | 1000 | 139178 / 1.65 s; 1530 / 36 ms | 184570 / 1.84 s; 2250 / 40 ms | 145962 / 2.08 s; 970 / 24 ms | 160154 / 1.57 s; 1290 / 26 ms |
  | 2000 | 266378 / 5.18 s; 1626 / 38 ms | 334938 / 5.38 s; 2314 / 44 ms | 282026 / 6.65 s; 970 / 26 ms | 292890 / 5.97 s; 1290 / 28 ms |
  | 4000 | 528010 / 23.7 s; 1626 / 44 ms | 587354 / 17.5 s; 2314 / 47 ms | 559338 / 34.2 s; 970 / 30 ms | 553882 / 31.2 s; 1290 / 31 ms |

  A ramp's values in pdlang mode equal libpd mode's over the whole render (rows `pls_l_65` .. `pls_q_longdel`: 65, 100, 300 and
  1000 ticks, two long ramps at once, a long ramp beside a `del`; `plt_a_osc1000` .. `plt_d_osc4000`: 1000-tick ramps into an
  `osc~`'s and a `phasor~`'s frequency (the `phasor~` builds on the run-time queue), two interleaved ramps into two `osc~`s, a
  4000-tick ramp; exact and line-exact in both pd modes).
  `sel` / `select` / `route` / `spigot` / `moses` (rows p295 / p296, `tests/cases/vanobj.mk`): a match bangs the case
  outlet, a reject sends the input out of the last outlet, `route` sends a list's rest (a lone float's empty rest is a bang) and a bang
  out of its reject outlet, `spigot` passes while its state (creation argument, right inlet) is nonzero, `moses` sends below its
  threshold left and at or above it right, and the right inlets act in message order. Where hvcc differs, the pd modes model Pd
  and hvcc mode keeps hvcc: Pd's one-case `sel` / `route` right inlet replaces the case (hvcc's does nothing), Pd compares a float
  case with `==` (`sel 0` matches `-0`; hvcc's hash, the bits, does not). Refused with their own text in the static build (the
  patch keeps its old text): a bang, a list or a symbol into `sel` / `select` / `moses` (Pd has no method for them), a list or a
  symbol into `spigot`, a symbol into `route`, a non-float into a right inlet, and in the pd modes a message into the right inlet of
  a `sel` / `route` with several cases (Pd's has none). Unit tests: `simflow_tests.rs`.
  A `sel` / `select` / `route` with no argument (rows p330, `tests/cases/vanobj.mk`): in the pd modes it is the box
  Pd's `select_new` / `route_new` make, one case over the float 0 with its float right inlet (x_connective.c; Pd posts
  nothing): the front end writes in the argument `0` (`PD_BARE_CONTROL`, `desugar.rs`, before every other rewrite), so every
  route lowers it as `sel 0` / `route 0`. hvcc mode keeps hvcc's refusal ("At least one argument is required."). Its right
  inlet sets the case on every route, as `route 0`'s does (below). Unit tests: `desugar/noarg_tests.rs`.
  **Symbols at load (the pd modes).** On the static loadbang schedule a symbol is a value of the simulation, as a float is
  (`Sim`, `sim.rs`; the timed path keeps the rules below it). `[symbol]` is Pd's (`@hv __pd_symbol`, the run-time queue's
  expansion): the creation symbol (the empty symbol without one), a bang outputs it, a `symbol` message stores and outputs, a float
  stores `float` and any other selector stores the selector (`pdsymbol_anything`; `set` included: Pd's `symbol` has no `set`), its
  right inlet stores a symbol without output. A `pack` with a symbol slot is Pd's `pack_*` (a slot starts as `symbol`; a list or
  an anything is `obj_list` over the inlets; the output a list, `list` first when slot 0 is a symbol). A message box may hold
  symbols when every box it sends to takes one (below); its `$k` are Pd's (`message_symbol` / `message_list`: a symbol message's
  `$1` is the symbol, a selector is dropped), and `set` replaces its contents (`message_set`; `add`, `add2`, `addcomma`, `addsemi`,
  `adddollar`, `adddollsym` and `click` are refused by name, as is a `set` into a box with `,` / `;` parts). `trigger` is Pd's
  `trigger_list` / `trigger_anything` (`Sim::pd_trigger`, on this schedule and the timed path; the run-time queue's `send_flow`
  alike): an `s` outlet sends the first atom's symbol, `float` for a float; an `l` outlet the message's atoms as the list a
  `[list <atoms>(` box sends, a bang the empty list; a `float` message is first its float, a bare `float` 0 and `float 3 4` 3
  (`pd_typedmess`'s `trigger_float`, `sim::pd_trigger_msg`). A message with another selector converts only to `a` and `b`: each
  `f`, `s` and `l` outlet posts Pd's `trigger: generic messages can only be converted to 'b' or 'a'` (an `error` print, one per
  outlet, right to left) and sends nothing; a `trigger` of a class's expansion (`stripnote`, `ctlout`, ...) does not post (Pd's
  class posts its own error): the static schedule refuses that message, the timed path sends nothing there, the queue sends
  nothing on an `f` outlet and refuses it on an `s` outlet. `msg::trigger_casts_pd` reads each cast by its first character, as `trigger_new`
  does, and refuses a pointer outlet `p` and a character Pd does not know with Pd's reason. The timed path's `print` writes a
  `list` message as Pd's `print_list` does (`list 4` as `4`, `sim::pd_print_msg`). The boxes that take a symbol: a message box, `print`, `trigger`, `send`, `bang`, `symbol`,
  a symbol-slot `pack`, the `list` objects, `sel` / `route`, Pd's `random` and `until`, and an embedded `soundfiler`; a symbol into
  any other box is refused naming it (a box that takes numbers: Pd posts "no method" or "inlet: expected 'float'"). A message box
  whose direct target is not one of them (nor a box every path of which reaches a `print`) keeps its old refusal. hvcc mode keeps
  every hash rule and text. Rows p339 (`tests/cases/vanobj.mk`: exact and line-exact in both pd modes);
  unit tests `simsym_tests.rs`. pdlang's root `$0` is hvcc's 1001 where libpd's is 1003, so a printed `$0-` symbol differs.
  **`route` with symbol arguments in the pd modes** (Pd 0.56-5 src/x_connective.c `route_list` / `route_anything`;
  `pd_route_types`, `prims.rs`, called by the static schedule's `Sim::pd_route_static` and the queue's
  `QSim::pd_route_types_q`, `symvals.rs`). A `route` whose first argument is a symbol routes by type: a list of 2 or more atoms
  (a `list` message, or atoms led by a float) to a `list` case (sent as it came, `outlet_anything` when a symbol leads, so
  `list foo 3` leaves as `foo 3`), a bang or an empty list to `bang`, one float (a float, `float x`, `list x`) to `float`
  (`outlet_float`), one symbol (`symbol x`, `list x`) to `symbol` (`outlet_symbol`); any other selector matches the cases by
  name and sends the rest (`foo 3` -> `3`, `foo bar 2` -> `bar 2`, `foo` alone a bang); no match sends the whole message on the
  reject outlet (`outlet_list` of a list's atoms, so `list 5` into `route list` is rejected as `5`). A case's output passes by
  its `__slice` (the message is already Pd's outlet's); a float argument of such a box is the empty symbol and matches
  nothing. A `pointer` case matches no message (pdlang has no pointer atom); a `float` message with a symbol argument and a
  `pointer` message are refused by name (Pd posts "bad arguments"). A run-time selector on the queue is `route_anything` at run
  time (`QSim::sel_id`). The rule holds for every symbol `route`, a plain-selector one (`route set`) and those of the
  expansions (`change`'s `route bang set`, `until`'s `route bang`): a run-time float into one is routed by its type at
  compile time, where hvcc's switchcase compares its bits with each case's hash at run time (the same output but for a
  float whose bits are a hash). A `route` whose first argument is a float keeps the float rules above, and hvcc mode keeps hvcc's
  `__switchcase` (a hash of element 0, or of element 1 after `symbol`; `route float ...` wraps a lone float). Probes p341
  (`tests/patches/vanobj/`, rows of the compliance suite's `tests/cases/vanobj.mk`: exact and line-exact in both pd modes, the
  static schedule and the queue);
  unit tests `routetype_tests.rs`.
  **A float into `sel` / `select` / `route` in the pd modes** (Pd 0.56-5 src/x_connective.c `sel1_float`, `sel2_float`,
  `route_list`; `sim::pd_float_hit`). A user box compares a float with its cases by Pd's float `==`, not by hvcc's
  `__switchcase` bits: -0 matches a 0 case and a -0 case matches 0. The box's type is its first argument's (`select_new`,
  `route_new`): with a float first argument a symbol case is the float 0 (`atom_getfloatarg`; `sel 1 a` sends a 0 out of
  outlet 1), with a symbol first argument a float matches no case. libpd's `-ffast-math` build compares with `comiss` and `je`
  alone, which a NaN operand satisfies, so a NaN takes a float box's first case. The static schedule and a constant on the
  queue pick the case at compile time; a run-time float on the queue tests a zero case as `!(v != 0.0f)`, any other float
  case by its bits (one bit pattern is `==` to it; a NaN case is refused), and its first case as `!(v < c || v > c)` when
  the interval fold cannot rule out a NaN (`QSim::switch_at`). A one-case float box with its right inlet wired holds its
  case in a cell (`floatinlet_new`): the static schedule matches when the two are `==` or either is a NaN
  (`Sim::pd_set_case`), the queue's `__pd_sel1` / `__pd_route1` misses only on `v < k || v > k` (`QSim::pd_case_ne`), so
  a NaN float or a NaN case matches and -0 matches 0. A symbol into a float box takes the reject outlet (`sel1_symbol`,
  `sel2_symbol`; `route_list` rejects a list whose first atom is no float). The `__switchcase`s inside other objects' expansions
  (`spigot`, `delay`, ...) keep their compare, and hvcc mode keeps hvcc's. Rows `tests/cases/qfeq.mk` (exact and line-exact
  in both pd modes, the static schedule and the queue); unit tests `qfeq_tests.rs`.
  **Three control boxes in the pd modes** (Pd 0.56-5, src/x_connective.c; rows p332, `tests/cases/vanobj.mk`; unit
  tests `expand/ctlfid_tests.rs`, each row's trace the one vanilla Pd printed). hvcc mode keeps hvcc's expansions for all three.
  (1) A bang into `unpack` outputs nothing: `unpack` has only a list method (`unpack_list`) and a bang is the empty list, where
  hvcc's `__slice` passes the bang on. The static schedule (print-only or lifted) and the run-time queue drop it at each of the
  expansion's `__slice`s (a case of a matching `route`, a `sel`'s case bang); hvcc mode's lifted `unpack` keeps its refusal of a
  bang (above). (2) A float into a one-case float `route`'s right inlet sets its case (`route_new`'s
  `floatinlet_new`): the static schedule keeps it under the `__switchcase` (`Sim::pd_set_case`, lifted or print-only) and compares
  with Pd's `==` from then on; the run-time queue gives a `route` with one float argument and its right inlet connected a
  primitive of its own (`PD_ROUTE1`, `symvals.rs`): a cell holding the case, one run-time `==` against a list's first float, a
  match sending the rest (a bang when none is left) and anything else rejected whole (a bang as a bang, `route_anything` for
  another selector). A message other than one float into that right inlet is refused (`PD_ROUTE1_MSG_REFUSAL`; Pd posts
  "inlet: expected 'float'"), and so is a host receive wired straight to it, since a host message may be a bang or a list.
  A one-case symbol `route` with its right inlet connected (Pd's `symbolinlet_new` on the case) is `PD_ROUTE1` on the
  run-time queue too (`QSim::pd_route1_sym_q`): the cell holds the case's symbol id, which a symbol or a one-symbol list
  into the right inlet replaces (any other message is the "inlet: expected 'symbol'" post; one whose selector is a
  run-time symbol is refused, `PD_ROUTE1_SYM_MSG_REFUSAL`), and a message into the left inlet is keyed as Pd's
  `route_anything` / `route_list` key it (`prims::pd_route_key`: its selector, or a list's type word `list`, `bang`,
  `float` or `symbol`), the key's id compared with the cell's at run time, a match sending what the case outlet sends
  for that case and a miss the reject outlet's message (a run-time selector is compared as it is). The static schedule
  keeps the refusal of a message into that right inlet (`PD_ROUTE_SYM1_IN1_REFUSAL`, `prims.rs`). Rows
  `tests/cases/rsym1.mk`; unit test `pd_symbol_route1_sets_routes_and_posts` (`symvals_tests.rs`). (3) `[f]` / `[float]` outputs a list's first float alone
  (`pd_defaultlist`, `obj_list`), on the print-only schedule and the queue, where hvcc's `__var` sends the whole message on; so
  do the value GUIs `desugar_gui` makes a `float` cell of (`hsl`, `vsl`, `nbx`, `hradio`, a float atom: `hslider_list`,
  `my_numbox_list`, `gatom_list`, ...; rows p332l .. p332r), while a `tgl` keeps its own path (its list output already matches): a host message of 2 to 4 floats through `[f]` into a one-case `sel` whose right inlet is connected
  (`PD_SEL1`) is one float, and lowers (it was the `PD_SEL1_MSG_REFUSAL` of a list). A list of none or 2 or more atoms straight into
  that `sel` is Pd's `obj_list` (`sel1` has no list method, `pd_defaultlist`; src/m_obj.c): atom 1 into the right inlet
  (stored, or that inlet's "inlet: expected" post), the atoms past it dropped, then atom 0 into the left inlet; an empty
  list is a bang, the "select: no method for 'bang'" post (row `rs1_sl`, `tests/cases/rsym1.mk`). A message with another
  selector into that left inlet keeps the refusal.
  `clip`, `mtof`, `ftom`, `dbtopow`, `dbtorms`, `powtodb`, `rmstodb`, `change`, `swap` (probes p302 / p303): the schedule
  computes each value at compile time, in the pd modes as Pd's x_acoustics.c does (double, the image's glibc `exp` / `log`, then a
  float: `ops::pd_acoustic`, the same primitive the run-time queue runs; `mtof` gives 0 at or below -1500 and clamps above 1499,
  `ftom` gives -1500 at or below 0, `dbtorms` / `dbtopow` give 0 at or below 0 and clamp at 485 / 870, `rmstodb` / `powtodb` give 0
  at or below 0 and for a negative result) and in hvcc mode as hvcc's libs/pd abstractions do (float `pow` / `log2` / `log10`, no
  `mtof` clamp: `mtof 1600` is inf there; `mtof 0.5` is one ulp apart from Pd's). `clip` in the pd modes is Pd's `clip_float` (`f <
  lo ? lo : f > hi ? hi : f`: 5 into `clip 2 1` gives 1; hvcc's `min hi` then `max lo` gives 2) and a bang clips the stored float
  again (a bang into hvcc's `min` sends nothing); its right inlets store lo / hi. `change` drops a float equal to the stored one
  (the creation argument first) and a bang outputs the stored one; `swap` sends its left input out of the right outlet, then its
  stored right input (the creation argument first) out of the left one, and a bang repeats both. Refused with their own text in the
  static build (the patch keeps its old text; `dbtopow` / `powtodb` keep "is not a supported control target"): a bang, a list or a
  symbol into an acoustics class (Pd has only a float method), a list or a symbol into `clip` / `swap` / `change` (Pd spreads a list
  over `clip`'s inlets, hvcc does not), a non-float into a right inlet of `clip` / `swap`; a `set` message box into `change` is
  refused before, by the schedule's message parse (its symbol reaches a signal object). Unit tests: `simscalar_tests.rs`.
  `pack` / `unpack` with float slots only (a number, `f` or `float`; `pack`'s no-argument default; probes p314): `unpack` sends
  its outlets right to left (Pd's `unpack_list`; hvcc's template fans out to its last `__slice` first), truncates a list longer
  than its outlets (Pd posts nothing) and leaves the right outlets of a shorter one silent; a float is a one-atom list. `pack`
  stores a right-inlet float without output, sends the stored list on a left float or a bang, and spreads a list over its inlets
  (Pd's `obj_list`; hvcc's `__pack` stores the same elements), a longer one truncated. Refused with their own text in the static
  build (the patch keeps its old text, or the run-time queue's plan where that route builds it): in hvcc mode a bang into `unpack`
  (Pd's empty list sends nothing, hvcc's `__slice` passes the bang on; the pd modes send nothing), a symbol or a list holding one into either, a bang or a list into a
  right inlet of `pack` (Pd's float inlet posts), and in the pd modes a list out of any lifted class into a signal object (Pd
  spreads it over the object's inlets: `220 0.25` into `osc~` sets its phase; a `sig~` is refused too, since the pd modes put a
  `sig~` of their own in front of a message-fed signal inlet). hvcc mode keeps hvcc's element-0 read of such a list (rows
  p314s .. p314u, `hvprobes/`). A `pack` with an `s` / `symbol` / `p` slot and an `unpack` with a `p` slot (with an `s` /
  `symbol` slot too in hvcc mode) stay refused with their old text; `[unpack]`
  with no argument is Pd's `unpack 0 0` in the pd modes (`unpack_new`: two float outlets; the front end writes the arguments in,
  `PD_BARE_CONTROL`, probes p330) and keeps the expansion's refusal in hvcc mode (hvcc's "Unpack requires at least one
  argument."). Unit tests:
  `simpack_tests.rs`.
  `list append` / `prepend` / `split` / `trim` / `length` on floats (probes p316): in the pd modes the float creation arguments are
  used as Pd's x_list.c does (`list append 7` / `list prepend 1 2` start with that stored list, `list split 2` with that point, and
  `[list 9]` is Pd's `list_new`: `list append 9`), where hvcc's libs/pd/list.pd drops them (hvcc mode keeps both expand.rs refusals
  of an argument); without arguments the three modes lift the same forms (hvcc's `__list` has Pd's meaning there; rows p316b, c,
  e, k, l, m and the hvcc-only p316t of `tests/corpus/corpus.txt`). `append` / `prepend` join the stored list after / before the input
  and a right-inlet list replaces it without output; `split` sends a list of at least N atoms as its tail by outlet 1, then its head
  by outlet 0, and a shorter one whole by outlet 2, its right inlet setting N; `trim` passes a float list unchanged; `length` counts
  the atoms. Two things differ from hvcc and are Pd's in the pd modes for a lifted `list` (and one with creation arguments): a bang
  is Pd's empty list (`list length` gives 0, hvcc's `__list` 1; `list split` splits it, hvcc's passes it by outlet 2), and a
  negative split point is 0 (`list split -1` sends the whole list by outlet 1; hvcc's sends nothing). Refused with their own text
  in the static build (the patch keeps its old text): a symbol, or a list holding one, into a `list` (Pd's `_anything` methods;
  in the pd modes `split` / `length` take one, below; in hvcc mode a `[list 4 5(` message box is refused before, by the schedule's
  message parse, its `list` selector being a symbol), a non-float
  into `split`'s right inlet (Pd's float inlet), in hvcc mode a bang into `split` / `length`, and in the pd modes a list or an
  empty list out of a lifted `list` into a signal object (Pd spreads the one over the object's inlets and has no bang method for
  the other). On a print-only path without creation arguments too, the pd modes take Pd's methods for a bang into `list
  length` / `list split` (`sim.rs` `list_msg`: `list length` prints 0, `list split` sends the empty list by outlet 1, then
  outlet 0; hvcc mode keeps hvcc's 1 and outlet 2; `tests/cases/listbang.mk`). The pd modes also lift `list
  fromsymbol` and `list tosymbol` (section 12, "list fromsymbol / list tosymbol"). `list store` into a signal object
  stays refused with its old text, and so do `list fromsymbol` / `list tosymbol` in hvcc mode (the pd modes' `list
  store` methods on a print-only path, `list split`'s right inlet and a `list` fed back: section 103). Unit tests:
  `simlist_tests.rs`.
- **Symbol atoms carried by the simulation, floats only into signals (the pd modes).** The static schedule's simulation
  (`sim.rs`) carries a symbol atom through a list as Pd does, and only a float of it may reach a signal object. A message box
  sends Pd's list: `list a b ...` with two or more atoms led by a float loses its `list` word (Pd's box sends the list of the
  atoms after it, `messresponder_list`, src/g_text.c, the message a box `a b ...` sends); `list 4`, a list led by a symbol and
  a bare `list` (Pd's empty list, which the list objects' `__list` counts and splits as Pd does) keep the word. `print` writes Pd's `print_list` spelling (`list 0 7` prints `0 7`,
  `list foo` prints `symbol foo`, `list` prints `bang`; src/x_interface.c). `unpack` (each `__slice` carrying its slot's word,
  `expand.rs`) takes any message, its atoms as Pd's list method sees them (an anything is its selector then its arguments), and
  outlet `i` sends atom `i` by its slot's type, a symbol as `symbol s` (`unpack_list`, src/x_connective.c); an `unpack` with `s`
  / `symbol` slots is lifted, so `[list foo 3( -> [unpack s 0]` puts `3` into a `sig~`. `list split` / `list length` take a
  message holding a symbol (`[list foo 3( -> [list split 1]` sends the tail `3`). Refused with their own text: an atom of another
  type than its `unpack` slot or a pointer slot (Pd posts "unpack: type mismatch"), and, as before, a symbol message into a box
  that takes numbers (`/`, `f`, `sig~`: `pd_sym_sink_refusal`). A `pack` symbol slot is lifted too ("A loadbang-time
  symbol on its way to a signal object", section 106). hvcc mode is unchanged. The run-time
  queue's same rules: `qsim.rs` (`tests/cases/listsel.mk`). Unit tests: `simsym_tests.rs`; rows: `tests/cases/simsym.mk`,
  `listsel.mk`'s `plsel_d_static`.
- **An abstraction's creation arguments (the pd modes).** An abstraction given `gain 0.5` that parses its arguments at load
  and sets the float into a signal object builds on the static schedule: its `$1 $2` are substituted when it is expanded, so
  `[list append $1 $2]` is `list append gain 0.5`, `[route $1]` is `route gain` and `[symbol $1]` is `symbol gain`, and the
  lift admits them (`is_signal_lifted_value`): a `list append` / `prepend` with any creation arguments, a `sel` / `select` /
  `route` with symbol cases (the simulation's `__switchcase` and `pd_route_types` match a symbol case as Pd does: `route`
  by the selector, `route float` / `bang` / `list` / `symbol` by type) and Pd's `symbol`. Measured against libpd, exact and
  line-exact (rows `tests/cases/absarg.mk`, unit tests `absarg_tests.rs`), with Pd's reason for each outcome:
  - built, audible: `list append $1 $2 -> list trim -> route gain` (Pd's list `gain 0.5`, trimmed to the message `gain
    0.5`, `list_trim_list`, src/x_list.c; `route_anything` matches the selector), the same through `unpack f`, `list append
    $1 $2 -> list split 1` (the tail), `-> list length` (two atoms), `symbol $1 -> sel gain` (`sel_symbol`), `f $2 -> list
    prepend $1 -> list trim -> route freq gain`, two instances with other arguments, and an abstraction passing `$1 $2` on
    to one inside it;
  - built, silent as in Pd: `list append $1 $2 -> route gain` (route's list method matches a list's first atom against
    float cases only, so nothing leaves), `symbol $1 -> route gain` (a `symbol gain` message's selector is `symbol`: no case
    matches), and a reject outlet's `gain 0.5` into `[f]` / `[i]` (Pd's `float` / `int` have no method for the selector:
    "float: no method for 'gain'" is posted, as here, and nothing is sent; `pd_defaultanything`, src/m_class.c);
  - refused: the symbol, or a list or message led by it, reaching the signal object itself (Pd posts "inlet: expected
    'signal' but got 'symbol'" / "... 'gain'"; the lifted build refuses "a list from `<class>` into a signal object", and the
    patch reports its first build's refusal), a symbol into `[f]` (Pd's `pdfloat_symbol` converts the text or posts), and
    `[list $1 $2]` given `gain` (`[list gain 0.5]`: vanilla Pd creates no box, "list gain: unknown function", `list_new`,
    src/x_list.c; the static route gives the generic refusal, the run-time queue Pd's reason).
  hvcc mode keeps every refusal.
- **The empty symbol (the pd modes).** A message `symbol` with no argument (a bare `[symbol(` box, `[foo symbol(` through
  `route foo`, `[list symbol(` through `list trim`) reaches an inlet as the symbol method with the empty symbol
  (`pd_typedmess`, src/m_class.c: `&s_` unless a symbol argument follows), and so does a `symbol` whose first argument
  is a float (`[symbol 5(`, `[symbol $1(` fed a float, or a bang, whose `$1` is 0): `[symbol]` stores the empty symbol on
  either inlet. A run-time symbol argument keeps its symbol. The simulations deliver it so: `Sim::emit`
  (`sim.rs` `pd_empty_symbol`: the static loadbang schedule and the timed one) and `QSim::emit` (`qsim.rs`
  `pd_empty_symbol_q`: the run-time queue) hand each receiver `symbol ""`, so `print` writes `symbol ` (a trailing space),
  `list trim` sends the selector `` and `list length` counts 1. hvcc mode keeps the bare word. Unit tests:
  `emptysym_tests.rs`; rows: `tests/cases/emptysym.mk`, `tests/cases/symflt.mk` (a float argument). A `symbolatom` stays refused (`SYMBOLATOM_REFUSAL`). `list
  fromsymbol` takes the empty symbol as Pd does (the empty list) and `list tosymbol` makes it from a bang (section 12).
- **Still refused when they reach a signal object:** `list store`, `list fromsymbol` / `tosymbol` (hvcc mode), `value` / `v` (hvcc
  mode; the pd modes' lifted build models it, section 47), `until`, `line`,
  `random`, `makefilename` (unit tests
  `every_other_value_class_reaching_a_signal_object_keeps_its_text`, `the_classes_not_lifted_keep_their_text`; measured on the
  base of the first lift, `random 10` into a signal object builds in all three modes and `value` / `v` / `makefilename` in the pd
  modes, on other routes than this rule).

**Refused (13 NEW diagnostics, each a row of the negative corpus).** Reached from a `del` dispatch; a symbol
into `f` (hvcc stores a hash) or `pack` (a hash, or `msg_getSymbol(m, 1)` past the end); a lone `symbol` atom into a switchcase
(`msg_getHash(m, 1)` past the end; `SWITCH_LONE_SYMBOL_REFUSAL`, one text on the static schedule and the queue, hvcc mode only:
the hash rule is hvcc's, and the pd modes read a float as a float and a bare `symbol` as the empty symbol, as Pd does,
`tests/cases/symhash.mk`);
`sel`/`route`/`unpack` without args, `pack` bad args (hvcc rejects too); two cases with one hash (hvcc's C does not compile); a case Python reads as a number and Rust does not (`1_0`); a non-finite case; an abstraction with a symbol
or an extra arg; an edge into a missing inlet. Diagnostics raised inside an expansion name the user's object: `(inside `sel`, node 2)`.

**libpd / pdlang mode: `float` / `int`'s `send` and `float`'s `symbol` methods.** Pd's `float` and `int` have a `send`
method beside bang and float, and `float` a symbol method (src/x_connective.c at f009fd8d: `pdfloat_send`, `pdint_send`,
`pdfloat_symbol`). In the pd modes a message with either selector into the left inlet of `f` / `float` / `int` / `i`
reaches the `__var` of its expansion (the class is the box's origin), where the run-time queue (`QSim::pd_value_method_q`)
and the static schedule (`Sim::pd_value_method_s`, which also lets such a message past the static schedule's symbol-sink
refusal) take it as `pd_typedmess` dispatches it (`qsim::pd_value_method`):
- `send NAME` (a constant symbol): the stored value, an `int`'s truncated toward zero as the `(int64_t)` cast does (0, not
  -0, for a value in (-1, 0); the static schedule also gives the cast's -2^63 for a NaN or a value out of range, the queue
  `floor`'s value), to the receives of NAME, in the order a `send` object's message reaches them (on the static schedule
  through the delivery `list store`'s `send` uses, `Sim::pd_bound_send`). A name nothing is bound to is Pd's `NAME: no such
  object` post; an unconnected receive takes the value and does nothing. A name a table or another object than a receive
  may be bound to (a `value`, a `send~`, ...) is refused by name. `send` without a symbol (none, or a float) is Pd's
  `bad arguments for message 'send' to object 'float'` (`'int'`) post.
- `symbol S` into `float`: S's text read by C's strtod as Pd does (`qsim::pd_strtod`: leading white space, the longest
  numeric prefix, `inf` / `infinity` / `nan` in any case, a hexadecimal float; the unit tests compare it with the C
  library's `strtod`), the value rounded to a float, stored and output. Nothing read (`pqy`, the empty symbol of a bare
  `symbol` or of `symbol 12`, whose argument is a float) is Pd's `couldn't convert S to float` post. A hexadecimal float of
  more than 53 significant bits or outside the normal double range is refused by name (`PD_VALUE_HEX_REFUSAL`).
- `symbol` into `int`: Pd's `int: no method for 'symbol'` post.
- Any other selector into the left inlet (`set`, `foo`, a bare `abc`) reaches `pd_defaultanything` (src/m_class.c): Pd's
  `float: no method for 'set'` (`int: ...`) post, nothing stored or output (`qsim::pd_value_nomethod`). `desugar_gui`
  makes an unnamed `floatatom` a plain `[f]` and an unnamed `nbx`, slider, radio or `knob` a `[float 0]`, each marked by a
  comment (`desugar::gui_cell_class`), which Pd's GUIs answer with their own methods (`set` stores). Such a cell of a
  vanilla GUI takes its class's methods, not `float`'s, for every selector but bang, float, list and pointer
  (`qsim::pd_gui_cell_nomethod`): a selector the class has no method for is its `pd_defaultanything` post alone, named by
  Pd's class (`gatom: no method for 'foo'`, `hsl` for both sliders, `hradio` for both radios; `symbol` into a slider or
  radio, which has neither a symbol nor a list method, too); `symbol` into a `floatatom` stores and outputs 0
  (src/g_text.c `gatom_symbol`); a selector another of its methods takes (`set`, `range`, `symbol` into an `nbx`, ...)
  keeps the queue's value refusal (`QUEUE_VALUE_REFUSAL`) and the static schedule's symbol-sink refusal. A `knob`'s cell
  (ELSE's external), a named or `-fhost-gui`-listed GUI's (told apart by its generated receive / send box or the box
  table) and a cell of no known box keep those refusals for a selector `float` has no method for
  (`qsim::pd_value_maybe_gui`).
- Any message but a float (and a list) into the right inlet, a `floatinlet_new` (src/m_obj.c `inlet_wrong`): Pd's
  `inlet: expected 'float' but got 'symbol'` (`... got 'foo'`) post, nothing stored.
- A run-time symbol argument is refused (`PD_VALUE_RTSYM_REFUSAL`; the queue's run-time symbol rule refuses a `[symbol]`
  cell's value before it reaches the value object). hvcc mode keeps its hash refusals.

The posts are the queue's and the static schedule's `error` prints, so a row's trace is line-exact with Pd's posts
(`tests/cases/fsend.mk`, `tests/cases/fvalue.mk`). On the static schedule a message box holding a symbol may feed a value
cell (`sim::pd_box_targets_ready`), whose arm models these methods and refuses any other symbol by its own text.

A receive with no in-patch sender that the build does not expose (`--host-receive` lists other names, the driver's
default rule) is removed before any route sees it (`without_unexposed_recvs`). A connected message box's constant `send
NAME` message (in the pd modes, wherever it goes: a `float` / `int`, a `list store`, ...) counts as a sender of NAME there
(`host::pd_send_msg_names`, through `host::RtReach`): the receive is kept and the run-time queue lowers it as an in-patch
bus. It changes no host entry: the no-sender proof (`host::connected_plain_recvs`'s `sent`) does not count the message,
so under `--host-receive-all` the receive stays a host receiver as before. A `send` whose name another box builds
(`[list prepend send] -> [list trim]`) is not counted: one whose name has no lowered receive under a listed rule is
refused (`pd_value_send_unlowered_refusal`) rather than posting `no such object` where Pd might deliver;
`--host-receive-all` or `--host-receive=NAME` builds it. The static schedule counts the message too (`plan.rs`'s
senders, and `desugar::observable_values`, where a value object reaches the receives its wired constant `send`
messages name), so a loadbang `[send NAME(` into a value object whose receive is its only effect is lowered there.

**Not lowered (and why).** test_float (local abstraction `abs_float` + `declare -path` + a `floatatom`), test_route (abstraction
`route_test` + `declare` + `r \$0-pitch`): pdlang has no abstraction search path / `declare` / `$0` (refused, old text); test_select:
hvcc ITSELF does not match the golden (upstream `@unittest.skip("currently does not support right inlet")`; measured: hvN=G DIFF at line
8, while pdlang = hvcc native and emcc: natH / wasmE / wasmH MATCH); test_empty_message is an expect-warning test with no golden (pdlang
compiles it to a silent, print-less module; hvcc warns `WARNING_EMPTY_MESSAGE`, pdlang prints no warning).

**libm.** `mtof` (`powf`), `ftom` (`logf`), `dbto*` (`powf`), `*todb` (`logf`) fold on the container's glibc; the 141 mtof and 133 ftom
values and every probe print identically to hvcc native (glibc) AND hvcc emcc: no `%g`-visible libm difference was hit, nothing to
characterise. `dbtopow 1000` = `powf(10, 77)` overflows to `inf` on every target (printed `inf`).

## 12. The `list` family, `pack` symbol slots and `until`

hvcc's C was quoted verbatim, by file:line (`quotes.sh`), before the work. pdlang
lowers each class the way pd2hv does and folds it at the loadbang instant (`control::expansion` "list" / "until" / "pack",
`Sim::list_msg`, `Sim::list_store`, `Sim::prim` `__pack`).

**How pd2hv lowers `list`.** Every `[list ...]` is the abstraction `libs/pd/list.pd`: inlet (x55) → `pd @hv_obj __list \$1` inlet 0,
inlet (x192) → inlet 1; its outlets 0 / 1 / 2 → the abstraction's outlets x55 / x123 / x192. Only `\$1` reaches the heavy object
(`@hv_arg \$1 type string append false`): a bare `[list]` is `__list append` (the default), and every creation arg after the
sub-selector is DROPPED (measured: hvcc runs `[list split 2]` as a split at 0 — pdlang refuses, see below). There is no Python
object: `ControlList.get_C_init` emits `cList_init(&o, HV_LIST_<type.upper()>)` — a type outside `hvListType` (append prepend split
store trim length) is a C compile failure (measured: `list fromsymbol`, `list 3 4`). `__list` has 2 control inlets and 3 control
outlets (`heavy.ir.json`).

**`cList_onMessage` (HvControlList.c:391-510), op for op.** A message is a list of elements (float, bang, symbol, hash); `o->list`
starts as a lone bang (`cList_init`), and a lone bang is the EMPTY list for `cList_combine_lists` (:43-69). Helpers: `trim` (:72-94)
drops a leading `list` / `symbol` symbol (a lone one → a bang); `untrim` (:109-126) prepends `list` to a message whose element 0 is a
symbol, or makes a lone symbol `symbol <s>`; `slice(m, a, b)` (:129-158) returns elements `[a, b)` (`b < 0` → `len + 1 + b`), a bang if
empty / out of range, tagged `symbol` (one element) or `list` when element `a` is a symbol.
- inlet 0: `append` → `untrim(combine(trim(m), o->list))`; `prepend` → `untrim(combine(o->list, trim(m)))`; `trim` → `trim(m)`;
  `length` → `len(m)`, minus 1 after a leading `list` / `symbol` (NOT trimmed: a bare `list` → 0, a bang → 1); `split`: element 0 a
  bang → the message out of outlet 2 unchanged, else `m1 = trim(m)`, `split = (int) msg_getFloat(o->list, 0)`: `split > len(m1)` → m1
  out of outlet 2 (a lone symbol wrapped `symbol <s>`), `split >= 0` → `slice(m1, split, len)` out of outlet 1 FIRST, then
  `slice(m1, 0, split)` out of outlet 0; `split < 0` → nothing. The initial split point reads `data.f` of a bang (`msg_setBang`
  stores `data.s = NULL`) = 0.0f.
- inlet 1: `append` / `prepend` / `store` → `o->list = msg_copy(trim(m))` (a DEEP copy: symbol strings go into the new buffer);
  `split` → element 0 copied into `o->list[0]`; `trim` / `length` ignore it.
- `store`, inlet 0: element 0 a bang → `untrim(o->list)` out of outlet 0. Else `m1 = trim(m)`; when element 0 of `m1` is a symbol:
  `get i [n]` → `slice(o->list, i, n < 0 ? len : i + n)` (no `n`: `i + 1`) out of outlet 1 if the slice is a bang, else outlet 0;
  `set i v...` → overwrite from `i`, `count = i + k > len ? len - i : k` (superfluous items ignored, `i > len` does nothing);
  `insert i v...` → `slice(0, c) + v... + slice(c, len)` with `c = clamp(i, 0, len)` — the slices are TAGGED, so a stored list that
  starts with a symbol gains a `list` atom (probe l5: `[list a b x y list c 9]`); `delete i [n]` → `slice(0, i) + slice(end, len)`
  (`end = n < 0 ? len : i + n`, no `n` → `i + 1`, clamped to len; `i > 0` with `slice(0, i)` past the end gives a BANG, so
  `delete 9` empties a 4-element list); `append v...` / `prepend v...` → `combine(o->list, slice(m1, 1, k))` / the reverse (a lone
  symbol payload is tagged: `append symbol` adds `symbol symbol`); `send name` → `hv_sendMessageToReceiver` (refused, below); any other
  symbol, or a non-symbol element 0 → `untrim(combine(m1, o->list))` out of outlet 0 (data, not stored).

**`pack` symbol slots (test_pack_symbol).** PdPackObject turns `s` / `symbol` after the first arg into 0.0; `cPack_onMessage`
inlet j > 0 with a SYMBOL element 0 stores `msg_getSymbol(m, 1)` (the POINTER). pdlang keeps the slot's `s` marker on the `__pack`
node and accepts a symbol there only when element 1 exists and is a symbol and every successor is print-only; a symbol into an `f`
slot, or a lone symbol, keeps the section 11 refusal text (row `herr43_e03`).

**`until` (test_until).** `libs/pd/until.pd` is transcribed object for object (19 objects incl. its `print (heavy) until error`
whose raw label `(heavy)` is kept) and connection for connection. A count N gives N bangs (the `<` against N closes `spigot 0`; a
right-inlet message closes `spigot 1`, which is how test-until stops at 10 of 100); N < 1 prints `(heavy): input needs to be >= 1`; a
bang into the left inlet is dropped by `t f b` (no count) — hvcc's until is not Pd's unbounded loop. The loop is synchronous
recursion, so a long count hits pdlang's `MAX_DEPTH` (256) refusal (not measured against hvcc's C stack). This template is
hvcc mode's `until` on the static schedule. In the libpd / pdlang modes `until` is Pd's object on both paths: on the static
schedule one `@hv __pd_until` primitive whose loop `Sim::pd_until` runs as Pd's `while`, on the run-time queue
`expand::pd_until_tmpl` (section 87).

**Scope rule.** As section 11: `until` and `list store` are value objects lowered only when their output
is OBSERVED through `print` (no signal reachable); otherwise the text "value computation is not modelled by the static
loadbang schedule" stands (unit test `list_not_observed_through_print_keeps_old_refusal`). `list append` / `prepend` / `split` /
`trim` / `length` that reach a signal object are section 11's lifted classes, and so, in the pd modes, are `list fromsymbol` /
`list tosymbol` (below). `__list` relays symbols for the print-only analysis; `list length`
outputs only a float and is a symbol sink.

**list fromsymbol / list tosymbol (the pd modes).** Pd's objects (src/x_list.c at f009fd8d), each one primitive between the
box's one inlet and its outlet (`expand::pd_list_sym_tmpl`: `@hv __pd_list_fromsymbol` / `@hv __pd_list_tosymbol`), run at the
loadbang instant by the simulation (`sim::pd_list_fromsymbol` / `sim::pd_list_tosymbol`). `list fromsymbol` has only a symbol
method, which outputs the bytes of the name as a list of floats (`(unsigned char)`, `strlen` of them: the empty symbol is the empty
list, printed `bang`); a `symbol s` message and a list led by a symbol reach it (`pd_defaultlist` / `obj_list`, src/m_class.c,
src/m_obj.c: the atoms after the first go to inlets the class does not have). `list tosymbol` has only a list method, which a bang,
a float and a `symbol` message reach too (`pd_defaultbang` / `_float` / `_symbol`): each atom is `(char) atom_getfloatarg`, a
symbol atom reads 0, and the first 0 ends the symbol (a bang makes the empty symbol). Refused by name: a message either class has
no method for (Pd posts `list fromsymbol: no method for 'float'`, ...), and a `list tosymbol` code other than `!` to `~` less `,`
`;` `\` `$` (the characters Pd's `print` writes unescaped, `atom_string` in src/m_atom.c; a code outside a C `char` has no defined
conversion). Each takes a symbol on the static schedule (`sim::pd_sym_ready`); `list fromsymbol` is a symbol sink for the
print-only analysis, `list tosymbol` a relay. Reaching a signal object they are lifted (desugar.rs `is_signal_lifted_value`); a
patch the lift does not build keeps the base's text. The run-time queue refuses both by name (`prims::PD_LIST_SYM_QUEUE_REFUSAL`:
a list whose length is a run-time symbol's, a symbol made at run time), and a patch that needs the queue reports it after the
static text (`plan.rs` `queue_names_cause`). hvcc mode keeps hvcc's refusal (its `__list` has neither type: `e02` below). Unit
tests: `simlist_tests.rs` (`list_fromsymbol_and_tosymbol_*`); rows: `tests/cases/listsym.mk`.

**fudiformat / fudiparse (the pd modes).** Pd's objects (src/x_misc.c at f009fd8d), kept as their own boxes and run by the
simulation on the static loadbang schedule and the timed path (`Sim::pd_fudi`, `control/fudi.rs`; `plan.rs` takes them as control
sources and targets, the class check lowers them). `fudiformat` has only an anything method, which every message reaches under its
own selector (a bang `bang`, a float `float`, a float-led list `list`: `pd_defaultbang` / `_float` / `_list`, src/m_class.c): it
writes the selector, the atoms and, unless created `-u`, a `;` into a binbuf and outputs the bytes of `binbuf_gettext`'s text (each
atom `atom_string`'s: a float `%g`, a symbol with `;` `,` `\`, a space and a `$` before a digit quoted by a `\`; a `;` takes the space
before it and is followed by a newline) as a list of floats, each a C `char` (a byte past 127 negative). `fudiparse` has only a list
method, which a bang (no bytes), a float and a symbol (byte 0) reach too: each atom is `(char) atom_getfloat`, the bytes are read by
`binbuf_text` (whitespace splits atoms, `;` and `,` are atoms of their own, a `\` quotes the next byte, Pd's float grammar makes a
float, an atom holding a `$` before a digit a dollar atom, a 0 byte ends a symbol's name), and each `;` / `,`-separated message is
sent in order: a float-led one by `outlet_list` (a lone float by `outlet_float`), a symbol-led one by `outlet_anything`; one holding a
dollar atom is Pd's `fudiparse: got dollar sign in message` post and is not sent, and a selector the class has no method for is Pd's
"no method" post. Pd's `print` writes every atom after a message's first with `atom_string`, so the simulation's print quotes those
symbols the same way. Refused by name: a `fudiformat` mode other than none, `-t` or `-u` (Pd posts "unsupported mode" at load), a
`fudiparse` byte outside -128 to 255 (a C `char` conversion with no defined value), a name that is not UTF-8 or longer than
`atom_string` writes whole, and a `float` message led by a symbol (Pd's `badarg` post). The run-time queue refuses both by name
(`fudi::PD_FUDI_QUEUE_REFUSAL`: a list whose length is a run-time message's text length, the messages of a run-time list of bytes),
and a patch that needs the queue reports it after the static text (`plan.rs` `queue_names_cause`). hvcc mode keeps hvcc's refusal
(hvcc rejects both classes). Unit tests: `fudi_tests.rs`; rows: `tests/cases/fudi.mk`.

**oscformat / oscparse (the pd modes).** Pd's objects (src/x_misc.c at f009fd8d), kept as their own boxes and run by the
simulation on the static loadbang schedule and the timed path (`Sim::pd_osc`, `control/oscpkt.rs`; `plan.rs` takes them as control
sources and targets, the class check lowers them). `oscformat` holds an address and a type string: its creation arguments are
`-f <types>` first (two symbols) and the address, each atom `atom_string`'s after a `/` (a symbol that starts with `/` without
another; `set` replaces it). `format` sets the type string, or posts Pd's error for a letter other than `f` `i` `s` `b` and keeps the
old one. Its list method, which a bang, a float and a symbol reach too, writes the address (0-ended, padded to 4), `,` and one type
letter per atom (the next of the type string, or with none left `s` for a symbol and `f` otherwise) and the data: `f` the float's IEEE
bits and `i` its `(int)`, each four bytes high first, `s` the name padded to 4, `b` a size (the atom's `(int)` when a float not below
0, else all the atoms after it, cut to what is left) and that many bytes (a float as it is, a symbol its first byte); a float where
`s` is asked is Pd's `expected symbol` post and nothing is sent. `oscparse` (`-n`: an address part `strtod` reads, a partial parse
included, is a float) has only a list method: a symbol in the list is Pd's `takes numbers only` post; a `#bundle` is read element by
element; a message's address parts (each `/`-separated name), then its values (`f` as the float of its bits, a denormal and an
infinity as 0 by `PD_BADFLOAT`; `i` the signed int; `s` a string; `b` its size and bytes) are sent as a list after the address part
count on the right outlet; an unknown tag is Pd's post and the rest is still sent; a malformed packet is the post Pd makes for it and
nothing is sent. Refused by name: a creation `-f` with a bad letter (Pd posts at load), a float outside a C `int` or `char` where Pd
converts it, an `-n` part `strtod` reads as hexadecimal, infinite or not a number, an `f` whose bits are a NaN, a packet Pd reads past
the end of (a type string or a bundle element past the list), an unprintable unknown tag, a name that is not UTF-8, and a `float` or
`format` message of the wrong type (Pd's `badarg` post). The run-time queue refuses both by name (`oscpkt::PD_OSC_QUEUE_REFUSAL`: a
list whose length is a run-time packet's), and a patch that needs the queue reports it after the static text (`plan.rs`
`queue_names_cause`). hvcc mode keeps hvcc's refusal (hvcc rejects both classes). Unit tests: `oscpkt_tests.rs`; rows:
`tests/cases/oscpkt.mk`.

**Memory hazards in hvcc's C (refused, measured).** (1) `insert` / `delete` / `append` / `prepend` on a store build the new list from
POINTER copies of the old list's elements and then `msg_free(o->list)`: a kept symbol whose string came in through the right inlet
(`msg_copy`) dangles — probe l4 printed `G: list list \x02 9 x list c 7` from emcc hvcc vs `a` from native hvcc
on its first run. pdlang tracks, per stored element, whether its string lives in the store's own buffer and refuses a
rebuild that keeps one (`delete 0 -1`, which keeps nothing, stays accepted: test_list_store3). (2) A list object's outgoing message
may point into its own `o->list`; a message that re-enters the same list object during that propagation (a feedback path) may free it
— refused. (3) A pointer store (`set` / `insert` / `append` / `prepend` payload of a store, a `pack` `s` slot) of a symbol that may come
from another list object's buffer (any control path from a `__list` outlet, `list length` excepted) — refused (hvcc runs the probe
shapes fine today; not verified in general).

**Refused (14 rows of the negative corpus; hvcc's behaviour on each measured).** e01 a list reached from a `del` dispatch (hvcc accepts, prints at t = 1 ms); e02 / e03 a sub-selector
outside `hvListType` (hvcc: C compile failure); e04 creation args after the sub-selector (hvcc accepts and ignores them, unlike Pd);
e05 `send` (queued for a later block: runtime-timed); e06 the use-after-free (native != emcc); e07 re-entry; e08 a symbol split point
(hvcc reads pointer bits); e09 `get` without an index and e10 `set` before index 0 (hvcc aborts on `hv_assert`, rc -6, in the test
build); e11 / e12 list-fed pointer stores (hvcc accepts, output fine on the probe); e13 `until` with an arg (hvcc ignores it); e14 a
split point whose `(int)` cast is undefined (native != emcc). Of these hvcc REJECTS none at pd2hv; e02 / e03 fail in the C compiler.

**Not lowered (and why).** test_list_store2: `del` dispatch (prints at 30 / 130 / 230 ms), `symbol \$0-x` (`$0`, the `symbol` object)
and `send` (the input queue) — needs the timed-output work and `$0`.

## 13. The timed static class: `del` / `pipe` / `timer` dispatches reaching `print`

Spec: `docs/DESIGN-control-timed.md` §6 step 1 and its executable model (read-only here; since deleted). New hvcc
quotes: `crates/pdlang-control/testdata/ctltimed/hvcc_C_quotes.txt` (`quotes.sh`); the rest are in `timedmodel/hvcc_C_quotes.txt`.
Code: `crates/pdlang-control/src/control/` (`explore_timed`, `TimedPlan`), `crates/pdlang-codegen/src/lower/` (`build_timed_init`, `emit_timed_delivery`).

**When.** `ControlPlan::build` runs the unchanged static path first. Only a patch it REFUSES, that has a `del` / `delay` / `pipe` /
`timer` / `metro` / `line`, and whose control part has no edge to or from a signal object (the model's control-only subset; an
independent signal graph such as `osc~ -> dac~` is allowed) tries the timed path. If that also refuses, the static diagnostic is
reported unless the timed refusal is one of the NEW diagnostics below, so no earlier row's diagnostic moves. Every patch
the static path lowers keeps its plan, IR and bytes (`timed: None`).

**What it lowers.** hvcc's queue is run at COMPILE time with the same `Sim` as the static schedule (every value object, binop, unop, list,
bus, `,` message, `pd` sub-patch already folded at the loadbang instant now also folds inside a dispatch, because the whole history is
simulated in order), and these objects:

| object | hvcc | pdlang (compile-time simulation) |
|---|---|---|
| `del` / `delay` | `libs/pd/delay.pd`: `__switchcase stop` -> clear; else `[t b a a]`: clear, a float sets the delay, schedule a bang; right inlet sets the ms | the same; the delay is kept in ms (`ms2samples` of it at set time = at schedule time, one sr) |
| `pipe` | `libs/pd/pipe.pd`: inlet 0 -> `__delay` inlet 0, inlet 1 -> ms; only `$1` | `flush` (slot order, re-stamped to now, slot cleared first, then cancelled), `clear`, else a COPY of the whole message into the first free of 8 slots (none free: "A full delay" below) |
| `timer` | `libs/pd/timer.pd`: left = `currentTime` -> `[-]` k; right = `samplerate` -> `[/ 1000]` -> `[/]` k, then `currentTime` -> `[-]` -> `[/]` | value `((float) now - (float) start) / ((float) sr / 1000)`, f32, computed in `pdlang_init` |
| the queue | `HvMessageQueue.c`: by ts, FIFO on ties; dispatch `sendMessage` (the delay first clears its executing slot) | a list of nodes with a SYMBOLIC ts (a multiset of ms terms) and an insertion number |
| `print` | `cPrint_onMessage`, the message's own ts | an event (ts, label, atoms) |

**Sample-rate dependence.** A timestamp is `sum (hv_uint32_t)(fmaxf(0, ms) * sr / 1000.0)` over the delays on its path, so the ORDER
can depend on the run-time sr (`s(5) + s(5)` = `s(10)` at 48 kHz, 440 < 441 at 44.1 kHz; probe c6). Each pop compares two nodes. A
comparison `sum(x) <= sum(y)` is decided at compile time when it holds for every sr (common terms cancel; `x` empty; `x` dominated term
by term, since `ms2samples` is non-decreasing in ms), or when the path's earlier assumptions decide it (a sound linear bound on `r =
sr / 1000` from `floor(v)` in `(v - 1, v]` with a 1e-9 relative rounding margin). Otherwise the simulation FORKS. The result is a
decision tree over `sum(x) <= sum(y)` guards whose leaves are complete traces. Measured leaves: test_delay 3, test_pipe 2, test_timer 1,
t1 2, t3 6. At most 64 leaves, 256 events per leaf, 1024 dispatches per path, else refused.

**A full delay.** hvcc's `__delay` holds 8 pending messages (`__HV_DELAY_MAX_MESSAGES`); a schedule into a full one trips
`hv_assert` in hvcc's default build and, built with `-DNDEBUG` (as OwlProgram builds it), finds no slot and is dropped
(`HvControlDelay.c:51-62`). In hvcc mode the static path does the same: the schedule is dropped and the box gets one
`delay-pool-cap` warning (`TimedPlan::capped_warnings`, worded as the run-time queue's hvcc-mode capped pool), whatever
leaf of the tree dropped it. In libpd / pdlang mode a delay keeps every pending message, as Pd's `pipe` does (a new slot
whenever all are taken; the dispatch bound above still holds). Measured: r04 (9 messages at once into `pipe 5`), forms
pi18 and mk24 MATCH hvcc built with `-DNDEBUG` and their goldens, native + wasm (their 9th dropped); their pd-mode copies
and 5 more (12 pending, a `flush` and a `clear` of 10) are the p347 rows of `tests/cases/vanobj.mk`, exact and line-exact vs libpd.
Forms pi22 (`pipe 10`: 8 messages at 0..7 ms, 8 more at 20..27 ms) never has 8 pending at a practical rate, but at a rate
so low that every delay rounds to 0 samples all 16 tie at ts 0 and are pending at once: the exploration over every sr > 0
reached that ordering, and the 8-slot refusal stopped it before its leaf count passed 64, so the sample-rate floor (8 kHz,
`TIMED_SR_FLOOR_HZ`) was never tried. With the drop the full tree passes 64 leaves and the floor's tree has no drop:
no warning, 16 outputs, MATCH hvcc (its row `hvfctl-f72_pi22-hvcc`, `tests/cases/hvfctl.mk`).

**Run time** (`docs/STATE-ABI.md` 4m-4q). `pdlang_init` computes every distinct term once, walks the tree with `icmp ule` on u32 sums,
and stores the chosen leaf: per event its ts, its template (label + atoms, rodata) and each `timer` float. Nothing is printed from
init. Per sample, before the sample, `pdlang_process` delivers every event with `ts <= now` in table order (the HV_SIMD_NONE rule;
the print text depends only on (label, atoms, ts), so it is block- and SIMD-independent, DESIGN-control-timed §4), calling
`pdlang_host_print(ctx, label, ts, atoms, n)` with the event's OWN timestamp. An event past the last processed sample is never printed:
the trace ends where the host stops, like hvcc's `num_iterations x 1024` horizon (unit tests `horizon_bounds_the_trace`,
`process_time_delivery_and_horizon`: 0 / 1024 / 48000 / 48001 samples, partitions 1,7,64,480,13).

**Measured.** test_delay, test_pipe, test_timer MATCH all 7 columns + ARM; probes t1, t3, c1-c6
(c6 also at 44.1 kHz, `--probe-sr`) MATCH; n1, n7 rejected; 7 retired corpus-errors rows MATCH hvcc.

**Refused (NEW diagnostics, rows of the negative corpus, hvcc run on each; r04,
the 9th pending message, lowers now: "A full delay" above).**
- "needs hvcc's run-time message queue": `metro`, control `line`, and a `del` / `pipe` whose output reaches its own left inlet (the
  history is unbounded; DESIGN-control-timed §2). hvcc accepts all of them. test_metro, test_line, probe t2: section 14.
- a flushed message that re-enters the same delay: the self-rearming check refuses it first (row r05, hvcc accepts it), so the flush
  check is a defensive guard that no graph reaches today.
- a timestamp total `>= 2^32 / 192 kHz` ms (hvcc accepts r06 at 48 kHz: no wrap there; pdlang bounds for every sr <= 192 kHz).
- a non-finite delay time (hvcc fails its C compile on `1e+39f`).
- a `timer` output that reaches anything but a `print` inlet directly (its value is a run-time number; hvcc accepts).
- a `timer` creation arg, a `pipe` with more than one arg (hvcc drops them: not verified).

**Not lowered here.** test_loadbang (abstraction search + `declare`, w2's parser work); a timed dispatch that drives a signal object
(`herr40_e01_fanout_binop_after_del` stays refused: its del drives `line~` through a binop, outside this control-only class); host
input. Wrap of a `hv_uint32_t` timestamp is not modelled (bounded instead).

## 14. The run-time control queue: `metro`, control `line`, self-rearming delays

Spec: `docs/DESIGN-control-timed.md` sections 2-3 and 6 step 2, executable model (since deleted; read-only
here). Code: `crates/pdlang-control/src/control/`
(`build_queue`, `QueuePlan`, `QSim`, the reference machine `QMachine`), `crates/pdlang-codegen/src/lower/` (`build_queue_init`,
`build_queue_fns`, `emit_queue_delivery`). Layout: `docs/STATE-ABI.md` 4r.

**The reference machine's run bound.** hvcc mode builds loops hvcc's own C never leaves either (a `[f]` x `[+ 1]` fed
back into the `[f]`'s left inlet, an `until` counting to 1e+30 past the 2^24 its `[f]` x `[+ 1]` sticks at, a float sent back
into a running `until` at every step); the pd modes stop the same patches at Pd's stack limit in the plan itself. So that a
unit test meeting such a plan fails at once instead of running forever, `QMachine` (only tests run it) counts, per dispatch
(one queue node's message with every delay it flushes), the `QStmt::Loop` iterations and the `QStmt::CallSelf` nesting:
past `REF_LOOP_STEPS` (2^22) iterations or `REF_CALL_DEPTH` (2^12) nested calls it panics with `REF_RUN_UNBOUNDED`
("the queue's reference machine stopped an unbounded run: the patch loops without end in one message dispatch ..."),
naming the target. Every test's largest dispatch runs 2001 iterations and 498 nested calls. The compiled code is unchanged.

**When.** Only a patch the timed path (section 13) refuses with "needs hvcc's run-time message queue" (TIMED_QUEUE_REFUSAL: a
`metro`, a control `line`, a `del` / `pipe` whose output reaches its own left inlet) tries the queue. Every patch the static
or the timed path lowers keeps its plan, IR and bytes. A queue refusal
keeps the timed path's text as its prefix and appends `; the run-time control queue refuses it: <reason>`.

**What is lowered, and how.** The graph is the one pd2hv/hv2ir builds. `metro`, `line`, `del` / `delay`, `pipe`, `timer`,
`samplerate~` are expanded from the VERBATIM text of hvcc's `libs/pd/*.pd` (embedded as `LIB_*`; `pd @hv_obj <type>`
sub-canvases are the heavy primitive, `\$k` resolved against the creation args or the `@hv_arg` defaults, inlets / outlets
ordered by x). No `metro` or `line` semantics are written by hand: `line` is its 52-object body (an inner `metro`, `route stop
set`, `unpack`, `sel`, stateful binops) through the value-object expansion of sections 11 and 12 and the primitives below.
Receivers of `__hv_init` (every `loadbang`, the libraries' own included) fire deeper canvas first, then in parse order
(`PdReceiveObject` priority `depth*1000 - instance`), so `metro`'s own loadbang sets its period before the user's bang.

**A user `samplerate~` in hvcc mode.** hvcc builds it from libs/pd/samplerate~.pd, a control abstraction (any message
into its inlet makes `[samplerate(` ask `system` for `(float) sr`), although its name ends in `~`. A hvcc-mode patch
holding one, whose every class is lowered, goes to the queue FIRST (`plan.rs` `hv_samplerate_entry`); the expansion
replaces the box before any edge is classified, so it is never taken for a signal object. A patch the queue refuses
keeps the static / timed text. The pd modes keep the class refused.

**A user `bang~` in hvcc mode.** hvcc builds it from libs/pd/bang~.pd: `[loadbang]` and `[r __hv_bang~]`, both into its
outlet. hvcc's `process()` calls `sendBangToReceiver(0xDD21C0EB)` (`__hv_bang~`) after draining its inbound queue
(Heavy_NAME.cpp), so the bang waits in the inbound queue, stamped with that call's `blockStartTimestamp`, and the NEXT
call's drain moves it into the message queue, where its stamp (earlier than anything still pending) runs it first. The
outlet therefore fires once at load and then once at the start of every call after the first, each with the previous
call's start as its timestamp (a `del 1` behind it is already due in the call that runs it). A hvcc-mode patch holding
one, whose every class is lowered, goes to the queue first (`plan.rs` `hv_bang_entry`), and only there: the static
schedule holds no `bang~`, so the queue's refusal of such a patch is the patch's error (its text, located at the box the
queue refuses), never a static plan that drops the `bang~`. libs/pd/bang~.pd writes no `\$k`, so hvcc ignores the box's
creation args, and the queue drops them too (`queue_libs.rs` `QUEUE_LINE_EXTRA_ARGS_IGNORED`; `[bang~ 5]` bangs as
`[bang~]`, rows `fbat-f85_bg09-hvcc` and `tests/cases/hvbangn.mk`). The expansion makes `__hv_bang~` a host target, and
the module posts the bang as a host message after every call: the ctx ABI's exported
`pdlang_process` reads the call's first sample `t0`, runs the body (`pdlang_process.body`), then calls `pdlang_q_push`
with the `__hv_bang~` target and ts `t0` (`build.rs` `wrap_ctx_process_hv_bang`, `queue_init.rs` `emit_hv_bang_post`); the render ABI does the
same after each block. Traces equal hvcc's on calls of 48 to 144 samples (`crates/pdlang-codegen/testdata/bang/`). The post
takes a host node until the next call dispatches it. A `bang~` beside a host parameter keeps the host-parameter
refusal. The expansion's `__hv_bang~` stays a host target when the build exposes no plain receive (`host.rs`
`plain_host_recvs_all`; the CLI's default without `--host-receive-all`), since the module posts it itself. The pd modes
lower `bang~` as Pd's per-tick clock instead (`strict_tests.rs` `bang_tilde_lowered_in_every_mode_its_own_way`).

**`pipe` under `-fcompat=libpd`.** A user `pipe`'s `__delay` takes Pd's `pipe_list` instead of hvcc's copy of
the whole message (`qsim.rs` `pd_pipe_msg`; the rule and its Pd source lines are in `docs/DESIGN-pd-ticks.md`, "`pipe`
bang as built"): the slot's stored float is a state cell of the `__delay` node; a bang schedules it, a float or an
all-float list stores atom 0 (atom 1 first sets the ms), the delay inlet takes a float only. Any other selector is
refused. makenote.pd's inner `pipe` keeps hvcc's `__delay`. A `flush` (a makenote's `stop`, too) sends the pending
messages newest first, as Pd's LIFO hang list (`pipe_flush`, `makenote_stop`): a pool that may hold more than one
message (`QDelay::newest_first`) keeps each slot's schedule number, and its flush walks the used slots by it, newest
first; every other flush, and every flush in hvcc mode (hvcc's `cDelay_onMessage`), walks the slots in slot order.

At compile time each dispatch TARGET — the loadbang, and each `__delay`'s output for each message shape — becomes a
body: the depth-first propagation from that outlet, hvcc's call order, with message TYPES known and float VALUES
run-time f32. Primitives: `__delay` (inlet 0: `flush` / `clear` / schedule a copy into the first free of 8 slots; inlet
1: ms; inlet 2: `(hv_uint32_t) fmaxf(0, f)` samples), `system` (`samplerate` = `(float) sr`, `currentTime` = `(float)
ts`), `__var`, `__if`, `__switchcase` (a run-time float is matched by its binary32 BITS against each case hash, and a float
whose bits are `hash("symbol")` takes hvcc's `msgIndex = 1` branch; a pd-mode user `sel` / `route` compares as Pd's `==`, section
11), `__slice`, `__cast_b`, `t a/b/f`, message boxes
(`,` parts, `$N`), the control binops `+ - * / max min < <= > >= == !=` (`HvControlBinop.c` in f32; `/` is `k != 0 ? f / k :
0`, max / min are LLVM `maxnum` / `minnum` = `fmaxf` / `fminf`), unops on CONSTANTS only (folded), `print`, internal `s` /
`r` buses. Constant operands fold exactly as before (`binop_eval`); nothing that depends on a run-time timestamp, a state
cell or the sample rate is folded.

**The queue** is hvcc's (`HvMessageQueue.c`): nodes ordered by (ts, insertion number), so a message scheduled with the
current ts runs after every node already queued at that ts (FIFO, probe t2's `stop` at sample 240 cancels the tick queued
just after it). Per sample, before the sample, every node with `ts <= now` is dispatched in that order (`HV_SIMD_NONE`'s
`ts < n + 1`; the trace depends only on (label, atoms, ts), DESIGN-control-timed section 4): its delay slot is cleared
first (`cDelay_clearExecutingMessage`), the body runs with the node's OWN ts, then the node is freed (`mq_pop` after
`sendMessage`). The host's horizon bounds the trace exactly as hvcc's `num_iterations x 1024`. The capacity is static:
`N = 8 x D + 1 + F` nodes (D delays, F flushed delays). A compile-time abstract interpretation of every body (a Sched adds
one pending message, a `clear` / `flush` empties, an `if` takes the larger arm, iterated to a fixed point) PROVES at most 8
pending messages per delay — `del` / `metro` clear before they schedule (bound 1), j12's `7 \, 8` into `pipe 3` has bound
2 — or the patch is refused; the queue cannot overflow at run time.

**How often a plan is generated.** A generation pass (`build_queue.rs` `bq_pass`) is the unit of the plan's cost. A
build runs pass 0 once per probe round of the written texts' shapes and of the `makefilename` / ELSE `receiver`
domains (`bq_text_shapes`, `bq_mkfn_domains`), then passes 0 and 1 (`bq_passes`); a probe that finds other load-time
folds or receiver candidates restarts the build from the expansion (`BqRestart`) on the patch tagged with them.
`build_queue` runs that build up to four ways: with and without the host receivers that have an in-patch sender, and
with the capped delay pool only after both builds without it refuse. Two kinds of repeat are skipped, where the result
cannot differ. The builds with the capped pool are not run when the builds without it never reached a delay the cap
would take: the cap is read at that one point (`bq_delay_bounds`), so they would take the same steps to the same
refusal. And the control plan asks for the plan of one patch up to four times on its thread (the builds without and
with the lifted classes, each after its `value` trial): the last build on the thread is kept with the per-thread
settings it read (those the control-plan thread carries, and the timed plans' sample-rate floor), and a build of an
equal patch with equal settings returns its result and emits its warnings again. A build that prints a warning where no
collect keeps it is not kept, since a replay would not repeat each print. The restarts are not cut: a restart's passes
read the patch with other tags, and each probe round starts from the domains the round before found, so no pass of one
has the inputs of a pass of another. Measured on the three slowest steps of the ELSE census (an ELSE plate reverb at two
steps and a flanger, each refused by the queue before lowering): 1088, 208 and 1088 passes in 36, 8 and 36 builds before,
136, 26 and 136 passes after; release CPU, median of three, from 60.0, 10.7 and 59.0 s to 8.8, 2.0 and 8.6 s, with the
output unchanged. That includes `QSim`'s index of the wires into each node (`wires_in`), which a node's senders are read
from instead of a scan of every outlet's wires (alone: 57.5 to 41.1 s and 10.4 to 7.2 s on the two plate steps).

**Where the census's slowest compiles spend their time now.** Every compile of the census of those seven ELSE
abstractions (198 compiles, release, CPU median of three, each alone) takes under 10 s but three: the plate reverb's
third step (10.2 s) and last refused step (15.5 s) and the flanger's third step (10.0 s); the queue's slowest step,
the `receiver` refusal, takes 3.1 to 9.0 s across the seven. None of the three spends its time in the queue's
generation. Each reports twenty refusals, the default `-ferror-limit=`, and the driver builds the patch again after
each one it reports (docs/CLI.md, "Every refusal"), so the compile is about twenty builds of a patch of about 2240
expanded nodes; with `-ferror-limit=1` the same three take 1.8, 2.5 and 1.7 s. About 60 % of each build at the two
third steps (62 and 65 % of the samples under a profile) is the unknown-class check's "did you mean" suggestion
(`pdtree::unknown_classes`): it is computed for every box whose class is neither vanilla Pd's nor hvcc's, the boxes
of the loaded C externals included, which the driver then leaves out of its report, against every known class and
abstraction name, once per build. With no suggestion computed the three take 4.2, 10.7 and 3.8 s, output unchanged,
so that cost can be cut. What is left of the last step (its twenty refusals are `delread~` boxes) is the queue plan
of the whole patch at each build, 66 queue builds of 242 generation passes in all, three at each build. It is not
cut: each build reads the patch with one more box removed, so the kept build (above) never matches and no build has
the inputs of another, while a compile that stops at its first refusal takes 2.5 s.

**Measured.** test_metro, test_line, probe t2 and probe j12 MATCH all 7
columns + ARM; probes q1, q1 at 44.1 kHz, q2, q4 MATCH (goldens hand-written first; model == golden), negative n46
rejected; the retired rows r01 r02 r03 r05 MATCH; long renders (no golden) line-exact vs hvcc native + emcc: test-metro x
1000, test-line x 200, t2 x 1000, j12 x 1000, q5 x 1000 (19131 lines: three free-running metros, a counter, a retargeted
control `line`).

**Refused (NEW diagnostics, 9 rows of the negative corpus; hvcc ACCEPTS every one, measured).**
- a delay whose pending bound cannot be proven <= 8 — a `pipe` fed by a periodic `metro` (q46_r02, probe q3: hvcc prints
  q3's hand-written golden; the bound has no notion of time, so a 2 ms pipe behind a 5 ms metro is refused);
- a metro / delay period whose samples are not a `hv_uint32_t` at some sr <= 192 kHz (a constant; C UB in the cast);
- host input (a `r` with no internal sender, GUI atoms), a `;` remote send from a dispatch;
- a unop, or a binop other than the twelve above, on a run-time value (q46_r05 `sqrt`, q46_r06 `pow`);
- a symbol stored by a value object (hvcc stores its hash; q46_r07);
- creation args a libs/pd abstraction drops (`metro 1 120 permin`: hvcc ticks every 1 ms, Pd every 500 ms; q46_r08);
- a flushed message that can reach its own delay's schedule or flush (`HvControlDelay.c:37-41` orphans it). A `clear`
  returning during the flush is lowered (r05: hvcc's in-place memclear is mirrored and its trace MATCHES);
- bodies over 50 000 statements, 256 targets, or a synchronous message loop (depth 256).

**Honest limits.** A run-time float that drives a delay in samples or ms beyond `hv_uint32_t` is C UB in hvcc; pdlang
emits `fptoui` (not characterised against hvcc). Timestamps and insertion numbers wrap after 2^32 (24.9 h at 48 kHz; not
modelled). A NaN reaching `print` prints what the host's `printf` makes of it. A dispatch never reaches a signal object
(the queue path needs the control part decoupled from the signal graph, as the timed path does). ARM: link only (no
hardware run). A run-time ms into a delay is converted in f64 inside the dispatch (soft-double on Cortex-M4).

## 15. `stripnote` / `random` / `makenote` / `tgl`, the empty object box, hvcc's expect-error vectors

Code: `crates/pdlang-control/src/control/` (`static_lib`, `heavy_lang_names`, `LIB_TGL` / `LIB_STRIPNOTE` / `LIB_RANDOM` /
`LIB_MAKENOTE`, `Sim::prim` `__random`, `random_step`, `random_seed_of`, `check_hvcc_rejects`, `is_null_object`),
`crates/pdlang-codegen/src/lower/` (the dac~-less branch), `tests/cases/ctlvec.mk` (the expect-error rows). No ctx field is added:
`docs/STATE-ABI.md` is unchanged (random is folded at compile time; makenote's note-offs use the timed path's event table).

**How pd2hv lowers them (and so pdlang).** All four are `libs/pd` abstractions. Their text is embedded VERBATIM
(`LIB_*`, a unit test compares each with hvcc's file) and expanded by the queue's `lib_template` (one object per
record, `pd @hv_obj <t>` = the heavy object, `\$k` = the creation arg else the `@hv_arg` default, inlets / outlets by
x) inside the section 11 value-object splice. HeavyLang names reduce to IR names as hv2ir does: `floor` -> `__floor`
(HLangUnop), `slice` -> `__slice` (HLangSlice), `random` -> `__random` (HLangRandom). Nothing is written by hand
except the one new primitive, `__random`:
- `tgl` = `libs/pd/tgl.pd`: `[f 1]` -> outlet, `[f 1]` -> `[== 0]` -> its cold inlet. The GUI record's args reach
  tgl.pd, which has no `\$k`, so the size / init / nonzero-value args are DROPPED (a bang outputs 1, then 0, ...,
  whatever the nonzero value is: probe p47d's tgl B). `[== 0]` is the `_k` form (its right inlet has no
  connection), so a list `7 8` compares 7 with 8 and stores 0. Lowered like a fed `bng`: only with an input and
  both send / receive names (args 2 / 3, pd2hv `arg_index`) the literal `empty`; an input-less or named tgl keeps
  the host-input refusal.
- `stripnote` = `libs/pd/stripnote.pd` (19 objects): a 2-element list passes through `[spigot]` keyed on a `[f]`
  set to 1 by the list's 2nd element; a lone float is packed with the stored right-inlet velocity; either way the
  pair is emitted (velocity first) only when the velocity is non-zero. A bang does nothing (`[t b f b]`'s `f` drops
  it, HvControlCast.c).
- `random` = `libs/pd/random.pd`: `[__switchcase seed]` (`seed ...` -> `[slice 1 1]` -> `__random` inlet 1; every
  other message -> inlet 0) -> `[* \$1]` (range, default 2; the abstraction's right inlet is its cold inlet) ->
  `[floor]`. `__random` (HvControlRandom.c:27-46): inlet 0 `state = (u32)((u64 state * 279470273) % 4294967291)`,
  output `(float)(state >> 9) * 0.00000011920929f`; inlet 1, a float: `state = (hv_uint32_t) f`. pdlang folds it in
  f32 exactly (one f32 multiply; the literal rounded as the C compiler does) at compile time, on the static and
  the timed path (whose simulation runs in hvcc's order). A symbol is a sink for it (print-only analysis).
- `makenote` = `libs/pd/makenote.pd` (22 objects): its OWN `loadbang` sets `[f \$1]` (velocity) / `[f \$2]` ->
  `[max 0]` -> `[pipe]`'s delay; a pitch passes `[spigot]` (open iff velocity != 0), emits velocity then pitch,
  and schedules a copy in `[pipe]`, whose output emits velocity 0 then the pitch. It contains a `pipe`, so it is
  lowered by the timed path (compile-time queue simulation, init-time event table, delivery at each
  message's own timestamp). `makenote` is a timed class for `timed_eligible`.

**Loadbang order.** Every loadbang is `libs/pd/loadbang.pd` = `r __hv_init`; hvcc schedules ONE `__hv_init` message at
ts 0 and calls its receivers by priority `depth * 1000 - instance`, descending (PdReceiveObject.to_hv): deeper
first, then instantiation order. A library's loadbang is one canvas deeper than the object that instantiated it, so
makenote.pd's loadbang fires BEFORE the user's at the same level (test-makenote's first note needs it: velocity 60
is only set by it). pdlang fires every loadbang in that order from the root. The "more than one loadbang" refusal
counts the user's loadbangs only. Library loadbangs at one depth are ordered by node order;
they only initialise their own instance's state, so their relative order is not observable. A library loadbang at
the SAME depth as the user's (a user loadbang in a sub-patch, a makenote in the root) needs pd2hv's instance
counter: refused (row m47_r05; hvcc there fires the sub-patch's loadbang first and prints nothing).

**The empty object box.** `#X obj 110 77;` (no class) is pd2hv's "null object placeholder" comment with a
WARNING_EMPTY_OBJECT (PdParser.py). An empty object with no connection counts as a comment in
`is_control_only`, so hvcc's test-null_object renders silent stereo like test-empty_patch (pdlang prints no warning).

**Shapes hvcc rejects (`check_hvcc_rejects`, run first in `ControlPlan::build`; diagnostics carry "hvcc rejects it
too").** A top-level `inlet~` / `outlet~` (PdGraph.validate_configuration, ERROR_NO_TOPLEVEL_SIGNAL_LETS); two
extern receivers of one kind (`r <name> @hv_param` input parameter, `@hv_event` input event) whose names are
equal upper-cased (compiler.py check_extern_name_conflicts); a trigger cast other than `a b f s`
(PdTriggerObject, ERROR_TRIGGER_ABFS; pdlang's `s` refusal keeps its own text, since hvcc has `s`), in hvcc mode:
libpd and pdlang mode read Pd's casts (`a b f l s`, by the first character; `msg::trigger_casts_pd`) and refuse `p`
and an unknown cast with vanilla Pd's reason, not hvcc's. A
dac~-less patch reports such a diagnostic like any other (a lone `t f 1 2 b a e`): the lowering has no dac~-less
refusal of its own (docs/STATE-ABI.md, "No dac~"). `pack s f` names ERROR_PACK_FLOAT_ARGUMENTS.

**The expect-* vectors (`tests/cases/ctlvec.mk`).** hvcc's `_test_control_patch_expect_error` / `_expect_warning`
run only hvcc's generation (base_control.py:59-82). In the compliance suite an expect-error vector is a `refused` row:
pdlang refuses the patch in hvcc mode with a diagnostic holding hvcc's cause (test_pack_wrong_args,
test_trigger_invalid_args, test_extern_names_capitals, test_top_level_lets); test_tabread_no_args, whose argless
`tabread` has no connection and no name, is a `warned` row (pdlang drops the box with its `dropped-box` warning and
compiles the patch). test_empty_message (expect-warning) is a trace row against its hvcc golden: hvcc compiles it (a
warning only) and its binary prints nothing, and so does pdlang's; pdlang prints no warning.

**Refused (NEW diagnostics, 8 rows m47_r01..r08 of the negative corpus).**
- a `random` output before any `seed` (r01, r04 in a del dispatch): hvcc's initial state is
  `int(random.uniform(-2147483647, 2147483648))` from Python's UNSEEDED `random` at generation (HLangRandom.reduce);
  measured: 4 builds of r01 gave 4 different `cRandom_init` seeds, so no build of pdlang
  can reproduce it. hvcc accepts (prints a build-dependent value). pdlang lowers it: without `--random-seed`
  each box takes the default seed (section 30 (a)), a value as good as any one hvcc build's;
- a `seed` whose `(hv_uint32_t)` conversion is undefined in C: NaN, integral part outside u32 (r02 `-5`, r03 `2^32`;
  hvcc accepts and printed 0 on x86 gcc);
- a library loadbang at the user loadbang's depth (r05, above; hvcc accepts);
- the three hvcc-rejected shapes on other inputs (r06 top-level `outlet~`, r07 `@hv_event` names `Go` / `gO`, r08
  `t b x`): hvcc REJECTS all three at generation.

**Measured.** test_stripnote, test_random, test_makenote, test_tgl,
test_null_object MATCH all 7 columns + ARM, first run; probes p47a (stripnote note-offs / lists / bang), p47b
(random: 7 seeds incl. 0, a fractional seed, 2^32 - 256, `seed` alone, `seed foo`, a range change, three ranges),
p47c (makenote overlapping notes, velocity 0, durations from inlet 2 and a 3-element list, a 0 ms note-off after the
whole t = 0 instant, FIFO ties at 20 ms), p47d (tgl bang / float / list, a nonzero value 5 ignored) MATCH (goldens
hand-derived first; p47b's by `probes/derive_random_golden.py`, a transcription of the quoted C); n47 rejected;
long renders p47c x 1000, test-makenote x 100 MATCH hvcc native + emcc.

**Not lowered (and why).** test_select: pdlang already compiles it and equals hvcc native and emcc (natH / wasmE /
wasmH MATCH), but hvcc itself does not match the golden (hvN=G DIFF at line 8; upstream `@unittest.skip("currently
does not support right inlet")`), so it can never pass the 7-column rule. test_poly (lowered, section 82):
`libs/pd/poly.pd` needs `table` / `tabread` / `tabwrite` (`$0-pitches`, `$0-used`, `$0-ids`), `$0`-named internal
buses, and five nested non-`@hv_obj` sub-canvases (`pd count` x 4 inside `pd NoteOn` / `NoteOff` / `Stop` / `Clear`),
which `lib_template` does not expand; the front end inlines the embedded text of that file for a `poly` box instead
(`pdtree.rs` `EMBEDDED_POLY`), as it inlines a user abstraction, so the queue sees the body.

## 16. Strictness: no silent drop, a timing bound for metro-fed delays, print labels

Code: `crates/pdlang-control/src/control/`
(`check_lowered_classes`, `HVCC_CLASSES_*`, `hvcc_class_source`; `timing_bound`, `set_samples_lb`, `sched_count`;
`c_literal_label`), `crates/pdlang-codegen/src/lower/` (`build_graph_module` = the old body, then the class check). No ctx field:
`docs/STATE-ABI.md` is unchanged.

**Every box is lowered, neutral, or refused.** pd2hv resolves every `#X obj` box (user abstraction, `libs/pd_converted`,
`libs/heavy_converted`, `libs/pd`, `libs/heavy`, `libs/else`, `libs/cyclone`, `libs/<sub>/`, `__PD_CLASSES` + the binop
spellings, a float literal) and reports anything else as `ERROR_UNKNOWN_OBJECT`, connected or not. pdlang lowered only what
the signal walk (from `dac~`) and the control plan reach, so an unconnected unknown box would vanish. AFTER every other check
accepted the patch (so no refused patch changes its diagnostic), `check_lowered_classes` refuses the first node, in file
order, that is not: a `msg` / `text` / `restore` record; the unconnected empty box; a class pdlang lowers (`LOWERED_SIGNAL`,
`LOWERED_CONTROL`, a number box; `bng` / `tgl` only without a send / receive name); or, ONLY unconnected, a box hvcc makes
output-neutral: `declare` and `cnv` (their `libs/pd/*.pd` is one comment; the `-path` of a `declare` BOX is not a search
path, only `#X declare` records are), `block~` (pd2hv: a comment, WARNING_USELESS_OBJECT) and a named `table` (a buffer only
`tab*` / `array` objects read; none is lowered, so a read is refused). The diagnostic names the class and hvcc's verdict:
`hvcc rejects it too (ERROR_UNKNOWN_OBJECT ...)` when the class is not in hvcc's lists (embedded from the pinned checkout,
re-derived by a unit test), else `hvcc knows the class (libs/pd/X.pd), pdlang does not lower it yet` (hvcc may still refuse
the patch for another reason: s48_r04's `tabread` without a table). That is hvcc mode's text; libpd and pdlang mode
name the class's docs/VANILLA-SCOPE.md category instead (excluded with its reason, deferred, or "not lowered by pdlang
yet (a vanilla Pd class)") and, for a class vanilla Pd does not have, Pd's own "couldn't create" (`pdtree::pd_class_text`,
chosen by the class check, `classes::check_node_class`, in the pd modes). A `$` in a class name is the front end's (S6); user
abstractions are loaded (or refused) by the front end before lowering. Predicted set (committed first): 0 rc changes over
818 files (3 corpora, hvcc `tests/pd/**`, the earlier probes); measured: 0.

**A timing bound.** The section 14 counting proof has no time: `pipe 2` behind `metro 5` gains one pending message per
tick in the abstraction. When it cannot bound a delay X, `timing_bound` tries: X is scheduled only by the loadbang body
(target 0) and by the bodies of ONE delay M; X's ms / samples are never written (Dx = trunc(x sr / 1000)); M is scheduled
only by target 0 and its own bodies and its samples are written only at target 0's top level, with a value whose linear
lower bounds give v >= 1 and v >= alpha sr (metro.pd's `max 1` of `period * (samplerate / 1000)`, derived by a forward pass
over target 0 with exact constants / init cells); no `flush` reaches X or M. Then M's dispatches after init are exactly Dm
apart, a pending X message was sent in [tau - Dx, tau], and Dx / Dm < 2 x / (1000 alpha) for every sr > 0, so
pending(X) <= c0 + c (max(0, ceil(2 x' / alpha) - 1) + 1) (c0 / c: the most Sched(X) on one path of target 0 / of an M body;
1e-6 / 1e-5 margins for f32 rounding). Accepted iff <= 8; otherwise the section 14 text stays. q46_q3 and q46_r02 are lowered
(rows retired) and MATCH their goldens + 1000-iteration renders vs hvcc native + emcc; a tie probe (pipe 8 behind metro 4:
the pipe's message, queued earlier, prints before the tick at the same ts) MATCHES. Still refused (hvcc accepts): a pipe
longer than ~4 periods (s48_r10: the factor 2 covers low sample rates where Dm is truncated), a metro period written at run
time (s48_r11), a delay fed by two delays.

**Print labels.** hvcc writes the label into a C string literal (`cPrint_onMessage(_c, m, "<label>")`) after
`split_line` turned `\ ` into a space; measured: `a\ b` -> `a b`, `a\ \ b` -> `a  b`, `\ ab` ->
` ab`, `a\\b` -> `a\b` (all lowered, MATCH); `a"b`, `a\,b`, `a\;b` fail hvcc's C build (refused); `a\$1` -> `a0`,
`a\$0` -> `a1001` (hvcc's `$` resolution, front end: refused); `ab\ ` -> `ab ` in hvcc but pdlang's front end keeps `ab\`
(a trailing escaped space is lost) -> refused, not misprinted (probe `herr/s48_r09_*.pd`, rc 15; not a
corpus-errors row: the `pdtree_corpus` driver counts its trailing `\ ` as a D2 carrier).

## 17. Several loadbangs, the `symbol` value object, `$` print labels

hvcc's source was quoted verbatim (the quotes checked against the checkout: 14 blocks, stale 0). Code:
`crates/pdlang-control/src/control/` (the loadbang block of `ControlPlan::build_mode`,
`LOADBANG_1000_REFUSAL`; `expansion` `"symbol"`, `SYMBOL_HASH_ARG_REFUSAL`, `is_value_obj`, `LOWERED_CONTROL`),
`crates/pdlang-front/src/pdtree.rs` (`DOLLAR_HELD`). No ctx field: `docs/STATE-ABI.md` is unchanged.

**Loadbang order.** A loadbang is `libs/pd/loadbang.pd` = `r __hv_init \$1` one canvas below its box [L1]. pd2hv gives
every receive-family object a CLASS-level construction counter `instance` [L2] and, with no explicit priority, the
priority `depth * 1000 - instance` [L4] (`get_depth`: root 1, +1 per sub-canvas or abstraction instance [L5]); hv2ir
moves the receivers' connections onto one `__receive` sorted by priority DESCENDING [L8]. PdParser constructs a
sub-canvas's objects when it reaches its `#N canvas` line [L6] and an abstraction's when it reaches its `#X obj` line
[L7], so `instance` order = TEXT order with every sub-canvas and instance read in place = the flattened Patch's nesting
serial. pdlang now emits every loadbang (user and library) sorted by (depth descending, serial ascending) -- before,
more than one USER loadbang was refused. Still refused: a loadbang creation arg beside another loadbang (it IS the
priority [L3]; not modelled); a patch of >= 1000 nodes with several loadbangs (instance differences could reach 1000
and invert depths; every receive-family object is, or is expanded from, one node, poly.pd excepted, which is not
lowered); a library loadbang at a user loadbang's depth (section 15's tie refusal). Measured: test_loadbang
MATCH x7 + ARM; probe q49a (root, a `pd sub`, an abstraction and a nested abstraction: `inner, sub, abs, root`, sub
before abs = text order at depth 2) MATCH; its reversed golden n49 is rejected; unit test `several_loadbangs_hvcc_order`.

**`symbol`.** `libs/pd/symbol.pd` is float.pd's shape: inlet(x13) -> `@hv_obj __var \$1` inlet 0, inlet(x124) ->
inlet 1, outlet [S1]. `__var`'s arg is `value_type: auto` [S2] and ir2c initialises a str with `cVar_init_s` (a hash)
and anything else with `cVar_init_f` [S3]; measured on the pinned hvcc: `symbol 0`,
`symbol 2.5` and a bare `symbol` -> `cVar_init_f` (0, 2.5, 0), `symbol foo` -> `cVar_init_s`. So a numeric `symbol` is
exactly `f` at run time [S4] and is expanded to the same `__var` template (static and timed paths share it); `symbol
<word>` is refused (`SYMBOL_HASH_ARG_REFUSAL`; hvcc accepts it), and a symbol INTO it keeps `f`'s refusal. Measured:
test_top_level_dollar_args (`symbol \$2` at the root = `symbol 0`) MATCH x7 + ARM; probe q49b (`symbol \$1` in two
instances, 5 and 7, the second set to 9 through its right inlet) MATCH; unit test `symbol_value_object`.

**`$` in print labels.** The front end resolves `print`'s args (DESIGN-parser §2.10), so `print_label` sees hvcc's
resolved token; nothing changed here. Probes q49c (`a\$0` in two instances, root `r\$0-x`, root `b\$1`) and e04c49 MATCH.

**Corpus effect (predicted before the run).** compare-bin vs the base build: corpus 2388 / 0, corpus-negative
336 / 0, the base's corpus-errors 852 identical + 12 emits that change from refused to emitted = exactly rows
herr35_h09_two_loadbangs (TEST_LINE + an unconnected 2nd loadbang; sweep.py vs hvcc PASS, SNR inf native + emcc ->
retired) and herr39_e04_print_label_dollar (retired). rc scan: 14 = the merge's 10 + test-loadbang + test-top_level_dollar_args.
New refusal rows r49_01 (loadbang priority arg) and r49_02 (`symbol foo`); hvcc accepts both.

## 18. Control tables: `table`, `#X array` graphs, `tabread`, `tabwrite`

hvcc's source was quoted verbatim (the quotes checked against the checkout: 25 blocks, stale 0), as was the GENERATED C of the
8 table vectors `hvcc_gen_C.txt` (made by running hvcc). Code: `crates/pdlang-control/src/control/` (`TableDef`, `table_defs`,
`table_ref`, `table_resolves`, `expansion` `"tabread"` / `"tabwrite"`, `Sim::table_prim`, `HV_TABREAD` / `HV_TABWRITE`
/ `HV_TABLEN`, `MAX_DEPTH_SIM`, `ControlPlan::build`'s stack thread), `crates/pdlang-front/src/pdtree.rs` (`array_decls`,
`Patch::arrays`), `crates/pdlang-codegen/src/lower/` (the ctx table slots, docs/STATE-ABI.md 4s).

**Declarations** (`table_defs`, run first in `ControlPlan::build` for a patch that uses control tables). An `#X array NAME SIZE TYPE FLAG`
record is read as pd2hv does [P3]: the `$`-resolved name atom split on ' ' (`NAME @hv_table` = extern), size
`int(Decimal(SIZE))`, the element type and save flag NOT read; every `#A` row of that array APPENDED in record order,
its start index ignored, a row with a non-number skipped [P5]; then, ONLY IF pd2hv finalizes the array, `finalize_array`
extends the values by `max(SIZE, n) - SIZE` zeros [P1], and a non-empty list sets the length to the number of values
[R1]. **The length (hvcc's source, [B1]-[B6]):** it is not
`max(SIZE, n)`, zero-padded, whenever `n != SIZE`: SIZE 3 + 4 values -> `[v v v v 0]` length 5; SIZE 5 + 2
values -> `[v v]` length 2; no values -> SIZE zeros. pd2hv keeps one `obj_array` per canvas and finalizes it only at
that canvas's `#X restore` or at the next `#X array` of the same canvas, so the LAST array of a ROOT canvas is never
finalized (length = n; `ArrayDecl::finalized`). Measured: j23 and g51d MATCH all 7 columns + ARM, hvcc agreeing with
the hand-written goldens; hvcc's own warning text ("resized to 4 values") contradicts its generated C (`data[5]`). A `table NAME [SIZE [@hv_table]]` object: length = SIZE, 0
when absent [P6]. Values are binary32 exactly as hvcc's C literal `{float(v)}f` [C1] (`c_float_literal`). Tables are
ONE public namespace at the root [P8] [R6]: a `$0` name is unique only by its resolved text (`1001-array2`), and a
second table of one name is refused (hvcc raises, [R4] [R5]). Under HV_SIMD_NONE (every oracle column) `size ==
length` [C2] [C4] [C5], so there is no padding to model. All of this is hvcc mode's reading: libpd and pdlang mode give an
`#X array` the points Pd holds, as the pd readers of the table read it (`pd_array_points`: `(int)SIZE` points, 100 when
<= 0, the `#A` values from point 0 with those past the size dropped, the rest 0; `graph_array` / `garray_list`,
`src/g_array.c`), so an array saved with fewer values than its size keeps its size there, in the tables the C
externals and the control `tabread` read too. A `table NAME [SIZE]` object holds Pd's points there likewise (`table_donew`,
`src/x_array.c`): the size read as a binary32 and truncated toward zero, 100 points when it is absent or below 1 (so
`[table t]`, `[table t 0]` and `[table t -3]` hold 100 points and `[table t 2.7]` 2), on the static schedule, the
run-time queue and the signal readers alike; a symbol size is refused, as Pd does not create the box.

**Readers and writers.** `tabread NAME` / `tabwrite NAME` are hvcc's libs/pd abstractions, transcribed object for
object with the file's indices (`expansion`): tabread = `route set` -> (`set`: `__tabread` inlet 1) | else `t f b`,
whose `b` drives tabread.pd's `symbol $1` -> `table $1 length` -> `system` -> `- 1` -> `min` inlet 1 and whose `f` goes
`max 0` -> `min 0` -> `__tabread` inlet 0 [P9]; tabwrite = inlet 0 -> `route set` -> (`set`: inlet 2) | else inlet 0,
inlet 1 -> inlet 1 [P10]. `route`, `t`, `max`, `min`, `-` are the existing lowering (so `route`'s float-bits match,
casts and stateful `min` are hvcc's). Three primitives fold on a compile-time copy of the tables (`Sim::table_prim`):
* `__tabread` [C6]: inlet 0 a float >= 0 with a table -> `x = (hv_uint32_t) f`; `x < len` -> output `buf[x]`; inlet 1 a
  symbol -> the table of that name, or NULL (later reads print nothing).
* `__tabwrite` [C7]: `x = 0`; inlet 1 a float >= 0 with `(u32) f < len` -> `x`, else `x` is kept; inlet 0 a float ->
  `buf[x] = f`; inlet 2 a symbol -> retarget (x kept).
* the length source `__tablen` stands for `symbol $1` -> msg -> `system` [C8]: it ALWAYS names the CREATION-ARG table
  (`$1`), so after a `set` the index is still clamped to the OLD table's `len - 1` and only then checked against the
  new table (probe p50d: `set rb` then `2` prints nothing; its Pd-style golden n50 is rejected).
A `tabread` / `tabwrite` counts as a value object (observable through `print` like section 11's; a `tabwrite` is
observed through its table, its outlet never sends). The tables live in the `Sim`, so the timed path (forks included)
reads and writes them in hvcc's queue order (`test_extern_table`: write at t 0, read after `del 1`; probe p50e).

**Recursion.** test-array's 100-step `f` / `+ 1` / `sel 100` loop through `tabread` is synchronous recursion deeper
than the old 256 bound (hvcc recurses on the C stack). The static / timed simulation now follows depth 4096
(`MAX_DEPTH_SIM`; the run-time queue keeps 256) on a thread with a 1 GiB virtual stack (`ControlPlan::build`); unit
test `deep_finite_recursion_is_simulated` (300 steps).

**Storage.** `docs/STATE-ABI.md` 4s: in a patch that uses control tables (a `tabread` / `tabwrite` or an `#X array`;
only such a patch has its declarations checked, so a signal patch's `table` objects keep their earlier checks), per
declared table `len` f32 words after every other ctx slot, written by
`pdlang_init` with the CONSTRUCTION contents. Run-time code does not touch them (every reachable read / write is
folded), so the ctx copy is hvcc's state before the loadbang; no host table API.

**Refused** (positioned; NEW rows r50_01..r50_09, hvcc run on each): two tables of one name
(hvcc rejects), an `@hv_table` name outside `[A-Za-z0-9_]` (hvcc rejects), a non-finite `#A` value (hvcc's hv2ir
crashes, no C), a `tabwrite` at an index past the end of the table a `set` retargeted it to (hvcc writes out of
bounds), in hvcc mode a fractional / non-integer `table` size (hvcc reads `int("2.5")` as 0: not modelled), a numeric `table`
name, a table read from the run-time queue (`metro`), a table over 2^20 floats, a `tabwrite` index >= 2^32 (C UB);
an argless `tabread` / `tabwrite` names hvcc's ERROR_MISSING_REQUIRED_ARGUMENT (test_tabread_no_args); a `tabread` /
`tabwrite` of an UNDECLARED table keeps its text (rows h06, s48_r04; hvcc rejects it too). Signal-rate
table objects (`tabread~`, `tabwrite~`, `tabread4~`, `tabosc4~`, `tabplay~`) stay refused, unchanged.

**Measured:** test_table, test_tabread, test_tabwrite, test_array,
test_variable_args, test_tabwrite_hv_table, test_extern_table MATCH all 7 columns + ARM; test_array_long still MATCH;
probes p50a-e MATCH (goldens written first, hvcc agrees: hvN=G), n50 rejected; `variable_args.pd` as a root
(`$N` = 0) = hvcc native + emcc. test_poly (`poly`) and test_list_store2 (host `r`) are not table problems.

## 19. GUI value objects: `floatatom`, the IEM GUIs, their send / receive names

hvcc's source was quoted verbatim (the quotes checked against the checkout: 24 blocks, stale 0), as was the GENERATED C of
test-float / test-gui / test-gui-send-receive (+ j23) `hvcc_gen_C.txt` (made by running hvcc). Code:
`crates/pdlang-control/src/control/` (`desugar_gui`, `GUI_NAME_ARGS`, `GUI_FLOAT_LIBS`, `gui_name`), called FIRST in
`lower::build_graph_module`, so every path (static, timed, run-time queue) sees ordinary objects.

**What pd2hv builds.** Every GUI is a library abstraction: `nbx` `hsl` `vsl` `hradio` `vradio` and `else/knob` are
`inlet -> float 0 -> outlet` [G8]-[G13] (no clamp to the limits, no rounding of a radio index, no init output, the
saved value not read); `floatatom` is `inlet -> f $1 -> outlet` with `$1` = the string `floatatom` (obj_args =
`line[1:]`), whose `__var` hvcc's generated C initialises to `0.0f` (measured; the coercion path itself not traced)
[G2] [G14]; `bng` = `__cast_b` [G16], `tgl` = `f 1` + `== 0` feedback [G17] (the section 11 / 15 expansions); `cnv` has
no ports [G18]; `symbolatom` = `symbol symbolatom` [G15]. A name at `arg_index` (send, receive) [G1] (floatatom:
receive `obj_args[8]`, send `obj_args[9]` [G2]) that is not `empty` / `-` becomes a NEW `send NAME` fed from outlet 0 /
a NEW `receive NAME` into inlet 0, created by `__create_send_recv` after every `#X connect` of the canvas: the `;`
message parts first, then all GUI sends, then all GUI receives, each in object order [G4] [G5] [G6]. Fan-out is in
connection order (§6), so a GUI's own `#X connect` receivers fire BEFORE its generated send (probe g51a; n51 with the
reverse order is rejected). A symbolatom's names are ignored by pd2hv [G2].

**pdlang** (`desugar_gui`) rewrites exactly that: floatatom -> `f` (init 0), the float-bodied GUIs -> `float 0`, a
NAMED bng / tgl -> names cleared (their library expansion as before), + the generated `send` / `receive` nodes and
edges appended in hvcc's order. A FED GUI whose value never leaves (no outgoing connection, no send name) and an
unconnected symbolatom (in libpd / pdlang mode one without both a send name and a receive name the patch sends to)
are inert (a comment); a fully unconnected floatatom / IEM GUI becomes its lowered body (never
dropped silently). An unnamed bng / tgl is not touched. Left exactly as it was (its refusal fires): a name that is a number or holds `$` / `\` / `"` / a space; a record shorter than pd2hv's index; a connection to
an inlet / from an outlet other than 0; send == receive; a receive name with no in-patch sender on a GUI whose value
never leaves it; a receive name with a second receiver (the instance-counter order of generated receives is not
modelled), unless the GUI is a display (an in-patch sender feeds it, its value never leaves: a comment, it has no
effect); a GUI send whose outlet feeds a
message box with `,` / `;` (pd2hv wires those remote sends first); `popmenu`. hvcc mode builds a connected
symbolatom as pd2hv does (`HV_SYMATOM`, a `__var` holding hash(`symbolatom`)), refused where the stored hash reaches
more than a print (`SYMBOLATOM_REFUSAL`).

**`symbolatom` in libpd / pdlang mode.** A symbolatom whose outlet or plain send name is used is Pd's symbol atom box
(src/g_text.c `gatom_*` at f009fd8d; `desugar::lower_pd_symbol_atoms`, after `desugar_gui`'s hvcc rewrites): a `symbol`
box tagged `PD_SYMATOM_TAG`, whose expansion is one `PD_SYMATOM` cell (`symvals::pd_symbol_tmpl`), the empty symbol at
load (a saved atom box keeps no value). Its methods, on the static loadbang schedule (`Sim::pd_symatom`) and on the
run-time queue (`QSim::pd_symatom_q`, the symbol an id of the plan's table, docs/DESIGN-symbols.md): a bang outputs
the stored symbol (`gatom_bang`, `outlet_symbol`); a `symbol` message, a float, a `float` message or a list stores
`atom_getsymbol` of its first atom (`gatom_set`: a float reads `float`, a `symbol` message with a float argument the
empty symbol) and outputs it (`gatom_symbol`, `gatom_float`, `gatom_list`: an empty list is a bang); `set` stores so
with no output and does nothing with no atom; any other selector is Pd's `gatom: no method for '<sel>'` post (the class
has no anything method), nothing sent; `param` is refused by name, and so is a message whose selector is a run-time
symbol on the queue. A send name is a generated `send NAME` from its outlet (`pd_symbol` to the name's receivers; Pd
gives the box no outlet then), a receive name some box in the patch sends to a generated `receive NAME` into its inlet
(no inlet then), each tagged `GUI_GEN_TAG` with the box, so the receive binds where the box is created (Pd's bind
order, section 20). A box with no connection, a send name and a receive name the patch sends to is not inert. One
nothing feeds (no connection into it, no receive name) never outputs: the never-fires pass drops it with its warning,
as before. Left as a placeholder and refused
(`PD_SYMBOLATOM_REFUSAL`, the static schedule's and the queue's text): a send name equal to the receive name (Pd posts
"atom with same send/receive name (infinite loop)" on every output), a name that is no plain symbol (`$1`, a number), a
connection out of a send-named box or into a receive-named one, a port other than 0, and a box `-fhost-gui` lists
(its own lowering, docs/DESIGN-host-gui.md section 3). A display (no outgoing connection, no send name) is dropped
with its chain as before (`display-chain`, `tests/cases/dispatom.mk`), and a receive name nothing sends to keeps the
`host-symbol-receive` rule below. The `[+ 1]` such a box may feed takes its `symbol` as Pd does: a `symbol` message
into the left inlet of an arithmetic box (src/x_arithmetic.c: a bang and a float method only) is Pd's
`<class>: no method for 'symbol'` post on the static schedule. Rows: `tests/cases/symatom.mk` (`syat_*`, each exact and
trace vs libpd in both pd modes; `syat_queue` and `syat_qmeth` on the queue) and `fbat-f84_sa05` (a send name).

**`listbox` in libpd / pdlang mode.** A listbox fed by a connection or a receive name whose outlet or send name is used
is Pd's list box (src/g_text.c `gatom_list`, `gatom_set`, `gatom_bang` at f009fd8d; `desugar::lower_pd_list_atoms`,
the boxes it leaves and its generated `send` / `receive` as for the symbolatom above): a `[t a]` tagged
`host::PD_LISTBOX_TAG`, which the class check and the drop passes read as a box that passes its input on. The stored
list starts empty. A bang or an empty list outputs it (`outlet_list`: one float a float, one symbol a `symbol`
message, a list led by a symbol with its `list` selector, no atoms a bang); a float, a `symbol` message or a non-empty
list stores its atoms and outputs them; `set` stores without output (`set` alone empties the box). Any other selector
(Pd's `gatom: no method for ...` post) and `param` are refused (`host::PD_LISTBOX_MSG_REFUSAL`). The static schedule
runs the tagged box (`Sim::pd_listbox`); before the queue's expansion `host::with_gui_sources` names it
`host::PD_LISTBOX`, which `QSim::pd_listbox_q` lowers on cells: a value cell per atom up to the host's atom cap
(`--max-host-atoms`, at least 4) and a code cell (0 empty, `k` for `k` floats, -1 for the box's one list shape holding a
symbol, its symbols constants); a bang branches on the code. On the queue a run-time symbol, a list past the cap, a
second list shape holding a symbol and a first one after a bang was lowered are refused
(`host::PD_LISTBOX_QUEUE_REFUSAL`). A chain that never fires keeps being dropped with its `never-fires` warning when it
holds such a box (`desugar/neverfire.rs`, Pd's `extra/output~.pd` `pd color`). A listbox left as a placeholder (a send
name equal to its receive name, a name that is no plain symbol, a wire to a port Pd does not give it) is refused, with
the static schedule's text or, past it, `host::PD_LISTBOX_REFUSAL`.

**Atom box names.** The pd modes' load reads the label, receive and send fields of every `floatatom`, `symbolatom` and
`listbox` through Pd's `gatom_unescapit` (src/g_text.c:627-631; `pdparse::pd_atom_names`, called by `pdtree`'s load):
one leading `-` is dropped, so `-x` is the name `x`; `-` (no name) and `--` (Pd's name `-`, which no reader tells from
none) are kept as written, and so is a `#` in a field with the `-` (`-#0-x` is the name `#0-x`). Before that, the load's
`$` resolution (`pdtree`'s `Expander`) bashes each `#` of a field without the `-` to `$` (how Pd before 0.52 saved a
`$`) and realises every `$0` / `$N` of the three classes' fields against the box's canvas, as the box's
`canvas_realizedollar` does when it binds its receive name and sends to its send name (src/g_text.c:1183-1189,
src/g_canvas.c:290-302): the root's `$0` 1001, a sub-patch its owner's, an abstraction instance its own and its
arguments; a `$N` past the arguments follows `resolve_raw_pd` (alone in the field it is `0`, beside another `$` it
stays). A name still holding a `$` (a `#` or `$` with no number after it, a `$N` left as written) is no plain symbol and
keeps its refusal. hvcc mode keeps the fields as written, as pd2hv
reads them. Rows: `tests/cases/atomname.mk` (`abn_*`, each exact and trace vs libpd in both pd modes; `abn_i_queue` on
the queue) and `tests/cases/atomhash.mk` (`ahs_*`: `#0` / `#1` / `\$0` names at the root, in a sub-patch and in two
abstraction instances, for each class, and `-#0-x`).

**Host input.** A value GUI (`floatatom`, `tgl`, `bng`, an IEM GUI) whose receive name has no in-patch sender and whose value
leaves it (an outgoing connection or a send name) is rewritten as above whatever its output reaches: pd2hv adds its
`receive` unconditionally, and a receive nothing sends to is a host receiver on the run-time queue (section 20), listed by
`pdlang_param_info`. The host value acts as Pd's does: `floatatom` stores and outputs it unclipped (src/g_text.c
`gatom_float`; the limits clip only a drag or a typed number, `gatom_clipfloat`), `tgl` outputs the float it is sent and
toggles on a bang (src/g_toggle.c `toggle_float` / `toggle_bang`; hvcc's tgl.pd outputs 1, ignoring the nonzero value),
`bng` bangs on anything (src/g_bang.c `bng_float`). A `symbolatom` / `listbox` receive nothing sends to cannot be fed (the
host sends floats and bangs): with no incoming connection the box never outputs, the pd modes make it a comment and hvcc
mode builds a `symbolatom` as pd2hv does, each with the `host-symbol-receive` warning. Rows:
`tests/patches/vanobj/p310*` (vs libpd, `tests/cases/vanobj.mk`, host events `tests/patches/vanobj/<row>.events`); vs hvcc through
`tests/tools/param_vectors.py`, with hand-checked goldens kept outside this repository: a manual run
copies a row's `.pd` and its `<row>.golden.txt` into one dir, with the row's events as `<row>.events.txt` in
param_vectors' form (`send NAME 0 v` before the `process 512` of the host block each event's frame starts).

**Measured:** test_float and test_gui MATCH all 7 columns + ARM. test_gui_send_receive
is refused for ONE reason: `r nine_s` (node 40) has no in-patch sender (its only would-be sender is the symbolatom's
send name, which pd2hv ignores) = host input; its copy with that box replaced by an inert `t b` (g51e, golden = hvcc's
own) MATCHES, so every named IEM GUI, knob and floatatom works through its generated send / receive. Probes g51a-d
MATCH (goldens first, hvN=G), n51 rejected. test_poly: `poly` itself.

**Vanilla aliases and bare boxes (libpd / pdlang mode).** Before `desugar_gui`, the first front-end pass
(`else_knob_as_knob` -> `pd_class_aliases`, desugar.rs) gives every box of a vanilla Pd alias its target's class:
`toggle` -> `tgl`, `hslider` -> `hsl`, `vslider` -> `vsl`, `my_numbox` -> `nbx`, `my_canvas` -> `cnv`, `rdb` /
`radiobut` / `radiobutton` -> `hradio`, `fswap` -> `swap` (Pd's `class_addcreator`: the same `_new`, the same
arguments). An iemgui box with no creation arguments then takes the record of the state Pd's `_new` gives it
(`PD_BARE_IEMGUI`: names `empty`, init clear, a slider's range 0..127, an `nbx`'s -1e+37..1e+37, a radio's 8 cells, a
`tgl`'s nonzero 1), so the rest of this section applies to it unchanged. The loader reads a sub-canvas closed by
`#X restore x y page` as a `pd` one (`pdtree::pd_page_restores`). `hdl` / `vdl` (`dial_new`: the radio with `x_compat`,
whose bang / float send `(index, 1)` lists, after an `(old index, 0)` list when the index changes) keep their names,
take the radio's default record when bare, get their send / receive boxes as `hradio` does, and are then lowered to a
graph of vanilla boxes (`desugar/dial.rs`: a `route` of bang / float / `set` / `single_change` / `double_change` / list, a
longer list taken as its first atom, the
index state in `[f]` boxes, a `!=` and `&&` against the change flag, two `pack` lists; the init flag a `loadbang` at the
dial's index), on the static loadbang schedule and on the run-time queue alike; a dial with the same send and receive
name, cells outside 1..2048 or a record that is not the saved 15-atom one keeps `HDL_VDL_REFUSAL`. hvcc mode keeps every
such box as written (hvcc has none of these names). Probes: the p202 rows of `tests/cases/vanobj.mk` and
`tests/cases/guidial.mk` (the compliance test suite).

## 20. Receives with no in-patch sender, `list store` `send`, the `symbol` hash name

Quotes: `crates/pdlang-codegen/testdata/hostrecv/hvcc_quotes.txt` (the quotes checked against the checkout: 21 blocks, stale 0) and the GENERATED C of
test-gui-send-receive / test-list_store2 / test-poly `hvcc_gen_C.txt` (made by running hvcc). Code: `crates/pdlang-control/src/control/`
(`ControlPlan::build_mode` / `build_mode_core`, `HostLess`, `raw_reaches_signal`, `desugar_gui`, `list_store`'s `send`
arm, `symhash_ok` / `HV_SYMHASH`, `TimedPlan::deferred`), `crates/pdlang-codegen/src/lower/` (`DeferredRt`,
`emit_deferred_delivery`, the warning). Layout: `docs/STATE-ABI.md` 4qa-4qe.

**What hvcc does.** Every control `receive` is built and grouped the same way whether or not anything in the patch sends
to it [R1]-[R4]: it becomes a case of `scheduleMessageForReceiver`, the switch over receiver hashes the host (and the input
queue) dispatch through [R5] [R6]. An in-patch `s NAME` resolves its receivers by name at compile time and calls them
directly [R7]. hvcc has no run-time-named `s`: a connection into an `s`'s right inlet is an hvcc ERROR, an argument-less
`s` only a warning (name '') [S1] [S2]; a message box's `;` part becomes a `send <literal>` [S3] [S4]. The ONLY
run-time-named send in hvcc's C is `list store`'s `send` [S5] [S6]: element 1 a symbol -> its string hash, a HASH ->
itself, anything else -> hash 0; `untrim(o->list)` goes to `hv_sendMessageToReceiver` with delay 0, i.e. into the INPUT
queue stamped `blockStartTimestamp` (the start of the current `process()` call) [S7]. `process()` drains that queue FIRST
[S8], so the receivers run at the start of the NEXT call, before its own messages (an older timestamp goes before the
head, ties FIFO [S11]), and `print` shows the stamp, the start of the call the send was made in [S12]. hvcc's test main
calls `process` with 1024 samples [S12]. `symbol <word>` is a `__var` initialised with `cVar_init_s` = a HASH (section 17);
banged it outputs the hash, which `send $1` copies into element 1 (test_list_store2's `symbol $0-x`).

**Receives with no in-patch sender in pdlang.** hvcc's receiver switch covers EVERY connected `receive`
([R1]-[R6]; quotes HR04 HR10, HA01-HA08), so a host can address any of them by the hash of its name.
pdlang's rule:

- **The inert lowering.** A control `r` / `receive` with no in-patch `s` / `send` of its name is lowered as never
  firing -- exact for every run without host message input -- when its output cannot reach a
  signal object (`raw_reaches_signal`). ONE `pdlang: warning:` per name on stderr; the exit code and the emitted bytes are
  those of the same patch without the receive. "No sender" is PROVEN: the only run-time-named sender is `list store` `send`,
  and the compile-time simulation runs every message exactly. `desugar_gui` keeps a GUI whose receive name has no sender when
  the GUI has an outgoing connection and cannot reach a signal object (its generated `receive` is then such a receive); an
  unconnected one keeps its refusal (s48_r05).
- **An unsent connected `r` is a HOST receiver.** On the ctx ABI the run-time queue takes the patch FIRST
  (`host::plain_host_recvs_all` in `plan.rs`): five dispatch targets per name (a bang and 1..4 floats), hvcc's hash, a
  type-4 "receive in" descriptor entry after hvcc's (pdlang's extension: hvcc's `getParameterInfo` lists externs only, HR11;
  `build_queue.rs` `bq_recv_in_params`), no warning. "No sender" is still proven (no `list
  store`, no `s` whose right inlet is connected, every `s` / `;` name readable) or the receive stays refused. A patch the queue
  does not take keeps the inert lowering, with the warning "is not lowered as a host receiver in this patch (the
  run-time control queue does not take it), so it never fires", and a refusal gets `; the run-time control queue refuses it:
  <cause>` appended. Where the queue refused the patch, the warning's parenthesis is its refusal, its box first: "(the
  run-time control queue refuses this patch: `until` (object 1): a bang starts a loop that nothing in the patch stops
  ...)"; the other causes (the receive has no outgoing connection, a box can send to a run-time-chosen name) keep "does
  not take it". A patch the static schedule finds no control in keeps no plan and no warning, except one whose refusal
  is the unstopped `until` (section 100.4 S6), which gets a plan holding only the warnings. On the render ABI (`pdlang_render`, no host input) such a receive never fires and the build warns, once per
  name.
- **A receive that HAS an in-patch sender is a host receiver too.** hvcc delivers the host message to it (probe
  j93e prints `P: 4`, `P: 2`). An in-patch `s` calls the receivers' code synchronously (HA01
  HA02); a host message is queued at its own timestamp (HR16 HR17), so at one timestamp the order is the scheduler queue's:
  FIFO on ties (HA03 HR18), the constructor's init message (loadbang) first (HA04) -- the host dispatch target
  does this. Every connected plain `r` (not extern, not a MIDI input name; a receive
  of a lib expansion's own is skipped) gets the five targets whether or not something sends to it. A patch with such a receive
  takes the run-time queue FIRST, whenever the queue accepts it. Where it does not:
  - the queue refuses the patch (`;` remote sends; a bound): the static or timed plan stays, the name has no
    descriptor entry and `pdlang_send` is the stub every ctx object defines (it answers 0 for every call; STATE-ABI.md
    "Entry points"), and the ctx ABI warns once per receive name with the queue's cause (`ControlPlan::no_host_input`);
  - the queue accepts the patch only WITHOUT the sent names (a bound: more targets or statements): it is built without
    them (no patch that builds without them is refused), `pdlang_send` answers 0 for those names' entries (the reference machine for
    their hashes, never the 1 of a hash nothing receives), and the ctx ABI warns (`QueuePlan::no_host_input`);
  - **a code-size limit.** Each such name costs five dispatch targets with the receive's whole downstream body, about 700 B of
    native / ARM code (measured: a first host receiver costs ~9.1 KB, the queue
    runtime, each further name ~0.7 KB). FascinationMachine V has 18 internal `$0` buses; making every one a host receiver took
    its ARM `.text` from 38096 to 49136 B (hvcc: 44860, so from smaller than hvcc's to larger). So `host::split_sent_host` admits the
    first `SENT_HOST_GLOBAL_MAX` = 8 global names (the buses a host is meant to address) and the first `SENT_HOST_LOCAL_MAX` = 2
    `$0`-derived names (hvcc numbers `$0` from 1000, a leading digit: "1002-vol"; private to an abstraction instance in Pd, the host
    must know the instance number) per patch, in file order; the others are left out exactly as the previous bullet, with ONE
    warning per cause naming up to three of them. Every probe, j93e and the corpus are under both limits. The limits are
    `--host-receive-all`'s only: a receive exposed by name (`--host-receive=NAME`, the next bullet) is admitted whatever the
    count, and only the queue's own bounds leave one out (docs/DESIGN-host-abi.md section 7).
  - an `s` whose right inlet is connected (an hvcc ERROR, HA05) leaves the patch with no host receivers and its old refusal.
- **Which receives are exposed (`--host-receive`).** The bullets above describe the receives that are
  EXPOSED to the host. The default is the reverse of hvcc's rule (every connected receive a host entry point): the public driver (`pdlang -c` /
  `-S` / `-emit-llvm`, every target), the `render-emit-*` commands and `dev queue-diag` expose a plain
  receive only when `--host-receive=<name>` names it, or every one with `--host-receive-all`; an extern receive (`@hv_param`,
  `@hv_event`, `@raw`, `@owl`), a MIDI input name and a value GUI's generated receive with no in-patch sender are exposed
  whatever the flags. The setting is a thread-local (`host::with_host_receives`, copied onto the plan's big-stack thread by
  `ControlPlan::build`) that `plain_host_recvs_all` filters by, so a named receive with in-patch senders takes the path of the in-patch-sender bullet above
  (uncapped: the limits above are `--host-receive-all`'s), and an unnamed one has no host target and no descriptor entry. An unexposed receive whose "no sender" is
  proven never fires: `host::without_unexposed_recvs` turns each such box into a comment (its index kept, its connections
  removed) before the lowering, with one `unexposed-receive` warning per name at its box, so no route sees it: a patch that took
  the queue only for it now takes the static schedule. A `--host-receive` name no receive uses warns `unused-host-receive`
  (`compile.rs`). `compile::Request::host_receives` is `None` (every receive exposed) for the library and with
  `--host-receive-all`. The harness chooses per runner: the rows compared with hvcc (hvcc exposes every receive), the probes
  under `harness/testdata/` (an idle `[r pin]` that keeps one on the run-time queue) and every row whose host events address
  plain receives (the `.events.txt` and plib's generated events) pass `--host-receive-all`, as do the irdiff's render kinds
  (its driver kinds take the public rule); a real patch with no host message (FascinationMachine in `tests/tools/fmpd.py`, a
  corpus row outside `harness/testdata/` in `tests/tools/pdref.py`) takes the default. FascinationMachine I-V's pd-mode renders
  are the same samples either way.

  The result codes are those of "Host message input" in STATE-ABI.md. A name with no receiver at all returns 1, as hvcc's
  `hv_send*ToReceiver` does (HA08). The reference machine (`QueuePlan::run_host`) and the JIT agree on the probes
  (`lower::host_input_tests`).

**`list store` `send` in pdlang.** In hvcc mode only on the timed path (a patch with a `list store` is timed-eligible; the static
path keeps its refusal text, which is then replaced by the timed verdict); the pd modes' static schedule sends at once
(section 103). Each receiver of the name, in hvcc's receiver
order (§9), must connect only to `print` inlet 0 (else refused: any other object would run at a host-block-dependent
time); each such print is a DEFERRED event `(send ts, template)` in `TimedPlan::deferred` (per leaf, in send order).
`pdlang_process` prints it at the first sample of the next block, stamped with that previous block's first sample
(4qa-4qe). So, unlike every other print, the trace depends on the host's block partition — as hvcc's does. A `send`
with fewer than 2 elements does nothing; a name element that is not a symbol or hash is refused (hvcc: hash 0). A
`symbol <word>` whose every outgoing edge goes to a plain message box whose every outgoing edge goes to `list store`
inlet 0 is lowered as `HV_SYMHASH` (a hash-valued var, banged only); its hash is accepted ONLY as a `send` name, any
other use is refused with section 17's text (r52_03: hvcc prints the hash `0x8FEA6375`).

**Measured.** test_gui_send_receive MATCH all 7 columns + ARM (its `r nine_s`
never fires, as in hvcc). test_list_store2 is refused (`prepend` rebuilds a stored list that keeps a symbol
copied in by the right inlet): hvcc's OWN emcc build prints garbage there (`1 2 3 4 5 6 8 7` for `... and 7`, hvN = G,
hvE != G), so it is not a trustworthy target; p52e (the same patch with its three
right-inlet lists numeric) MATCHES all 7 columns over 11 blocks, hvN = hvE = G. Probes p52a-d MATCH (goldens first),
n52 (the send delivered immediately) rejected; the retired rows e02, e05, r51_04 MATCH. test_poly: `poly` is
libs/pd/poly.pd, 556 lines with 8 REGULAR sub-canvases (NoteOff / Stop / Clear / NoteOn, each with a `count`),
`table $0-<name> $1`, `$N`-class objects and 20 run-time table reads / writes (`hvcc_poly_pd.txt`); pdlang's library
expander (`lib_template`) takes flat abstractions with `pd @hv_obj` heavy sub-canvases only, so `poly` is not lowered.

**Honest limits.** Receiver names are matched by STRING; hvcc matches the 32-bit hash (a collision between two different
names is not modelled). A host-less receive reaching a signal object stays refused. The deferred delivery is per block
(`i == 0`); a host that calls `pdlang_process` with 0 samples advances nothing. Not measured: a `list store` `send`
fired from a pipe flush; a `send` to a receive that ALSO has an in-patch `s` (the paths compose, but no probe holds it).

## 21. Signal -> control: `snapshot~`, the sub-patch `inlet~` control half, `threshold~`

Quotes (file:line, verbatim): `crates/pdlang-codegen/testdata/sigctl/hvcc_quotes.txt` (the quotes checked against the checkout: 16 blocks, stale 0); hvcc's
generated C of test-inlet / test-threshold: `hvcc_gen_C.txt` (made by running hvcc). Code: `crates/pdlang-control/src/control/` (`SigCtl`,
`ThrPlan`, `TAct`, `TS_ONE_SAMPLE`, the `Sim::timed_send` cases, `TNodeKind`), `crates/pdlang-codegen/src/lower/` (`SigCtlRt`,
`ThrRt`, the kernels after the sample's signal in `emit_block_loop`), the front end in DESIGN-parser §2.13. Cells:
`docs/STATE-ABI.md` 4qf-4qk.

**hvcc.** `snapshot~` = `__sample~f` [N1-N3]: ANY message stores its timestamp in ONE slot; `__hv_sample_f`, run with
the chunk's signal functions AFTER that chunk's messages [O1], reads the sample at that timestamp and schedules a float
at `(i + HV_N_SIMD) & ~mask` = i + 1 under HV_SIMD_NONE (test-inlet's 5.021 / 15.021 ms = samples 241 / 721; the golden
encodes HV_N_SIMD = 1, §2.4). `threshold~` = `__schmitt~f $1..$4` [T1-T6], per sample: the counter decrements first;
triggered and `val < rVal` with counter 0 -> state 0, a bang out of outlet 1 stamped with the current sample, counter =
`(int)(rDeb * sr / 1000.0f)` (float * DOUBLE sr); idle and `val >= tVal` -> state 1, outlet 0, `tDeb`. Its left inlet's
messages go `__switchcase set` -> `slice 1 1` -> sSchmitt inlet 1, which needs >= 4 elements and gets at most one
(`cSlice_init(.., 1, 1)` in the generated C): **hvcc's `set` is a no-op** (test-threshold's three `set`s change nothing;
probe p53c proves it). The right inlet's float sets state = (f != 0) and clears the counter.

**Where it is lowered: the timed path** (§13), because test-inlet needs prints at `del` times. A patch with a
`snapshot~` / `threshold~` object is timed-eligible, and its only allowed signal <-> control couplings are a message into
`sig~` / `snapshot~` / `threshold~` and a `snapshot~` / `threshold~` outlet (`timed_eligible`); every other patch keeps
its path and bytes. In the compile-time simulation:
- a message into `snapshot~` pushes a `SnapRead` queue node at `now` (unless one is pending: one slot) with a seq above
  every message's (`SNAP_SEQ`), so it pops after EVERY message of that ts, also ones scheduled later at that ts [O1];
  popping it records a `SnapArm` action at ts and schedules a `SnapOut` node at ts + ONE SAMPLE (a new exact term of a
  `TsExpr`, `TS_ONE_SAMPLE`, with its own comparison rules: never "dominated", a constant 1 in `le_constraint`, unit test
  `one_sample_term_comparisons`) with the next ordinary seq: FIFO behind messages queued earlier for that sample (probe
  p53a: `Q` at 241 before `P` at 241). `SnapOut` emits a print whose atom is `TAtom::Snap`; any other receiver is
  refused (like `timer`, a run-time value);
- a float into `sig~` records a `Sig` action (the value cell, before the sample); a float into `threshold~`'s right
  inlet a `SchmittState` action; its left inlet's messages nothing. Symbols into these three are safe (print_only).
- `threshold~`'s two outlets reach prints through bng's `__cast_b` only (`ThrPlan::outs`, in call order); the bangs are
  RUN-TIME events, printed by the per-sample kernel with ts = now (after the sample: the same trace order as hvcc's
  dispatch before the next chunk, since table events of this sample were delivered before it and those of the next
  after).

**Measured:** test_inlet and test_threshold (120 iterations) MATCH all 7 columns
+ ARM; probes p53a-d MATCH, negative n53 rejected; compare-bin and the rc scan = `crates/pdlang-codegen/testdata/sigctl/predicted.txt` (4 rc changes: the two
targets x 2). Unit tests (JIT) at 48 kHz in 1024 and 7 / 1500 / 64-sample blocks and test-threshold at 44.1 kHz (dead
time 4410 samples).

**Refused (NEW diagnostics, corpus-errors r53_01..08; hvcc ACCEPTS every one):** two `snapshot~` / two `threshold~` (the
order of their outputs inside one sample follows hvcc's signal-function order); a `snapshot~` output into anything but
a `print` inlet; a `threshold~` output into anything but `print` / bng; `snapshot~` args, non-numeric or > 4
`threshold~` args; a dead time whose int cast overflows at 192 kHz (C UB); a signal into `threshold~`'s right inlet; a
signal fan-in into a signal -> control object; a message into a signal-less sub-patch `inlet~` whose outlet 0 is wired
(DESIGN-parser §2.13).

**Honest limits.** One `snapshot~` and one `threshold~` per patch. Their values reach only `print`; no value computed
from a run-time sample enters the control graph (that is the run-time queue's job, §14, which does not reach signal
objects). The `snapshot~` / `threshold~` input is any signal pdlang's graph walk lowers, read raw (no dac~ `+ 0.0`);
the probes use `phasor~` (exact values) and `sig~`; a transcendental input would print libm-dependent digits
(not probed). Only HV_SIMD_NONE timing is reproduced (the oracle's). A control `line` / `metro` patch with these
objects goes to the run-time queue, which refuses them (not measured). ARM: link only.

## 22. Host message input and the MIDI input objects

Quotes (file:line, verbatim): `crates/pdlang-codegen/testdata/midiin/hvcc_quotes.txt` (the quotes checked against the checkout: 23 blocks, stale 0). Code:
`crates/pdlang-control/src/control/` (`MIDI_IN_CLASSES`, `MIDI_IN_RECEIVERS`, `LIB_NOTEIN` ... `LIB_MIDIREALTIMEIN`, `lib_template_opts`,
`midi_decoupled`, `build_queue`'s host targets, `QTarget::host`, `QE::Floor` / `QE::Ceil`, QSim's `__pack`, `QMachine::host_send`,
`QueuePlan::run_host`), `crates/pdlang-codegen/src/lower/` (`build_queue_push` = `pdlang_q_push`, `host_index_table`, the exported `pdlang_send`,
`QLayout::hcnt`). ABI: `docs/STATE-ABI.md` "Host message input". Driver: `tests/tools/midi_vectors.py`.

**What hvcc's test does** [D1]-[D6]. `test_midi.cpp` reads `test_midi.mid` and, for every event of track 0 in file order,
calls `sendMessageToReceiverV(<hash>, 0, ...)` (note on/off -> NOTEIN `(pitch, velocity or 0, ch)`, 0xA0 -> POLYTOUCHIN
`(pressure, note, ch)`, 0xB0 -> CTLIN `(value, cc, ch)`, 0xC0 -> PGMIN `(program, ch)`, 0xD0 -> TOUCHIN, 0xE0 -> BENDIN
`((d2 << 7) | d1, ch)`, ch 0-based; a realtime status, incl. the 0xFF end-of-track meta event, -> MIDIREALTIMEIN with an
undefined 2nd float), then ONE `hv_processInline` of 1024 samples. `__hv_midiin` is never sent, so hvcc's own build prints
nothing for test-midiin, whose golden has 465 lines: upstream marks it `@SkipTest`; here it is ORACLE-BLOCKED.
Every message has ts 0 and is drained after the constructor's loadbang [Q2] [Q4] [Q6].

**The MIDI objects** are hvcc's libs/pd abstractions, expanded VERBATIM (`LIB_*`) by `lib_template_opts` with pd2hv's rule
that a `\$k` with no creation arg is "0" [A1] (so `notein` = `notein 0`; an object takes as many args as its highest `\$k`;
more, or a non-number, is refused). Their bodies (`unpack`, `spigot`, `i`, `==`, `+ 1`, `max 1`, `t`, `f`, `loadbang`) go
through the existing value-object expansion; two primitives were added to the run-time queue: `__floor` / `__ceil` (libs/pd
int.pd, `floorf` / `ceilf`, `llvm.floor` / `llvm.ceil`) and `__pack` on run-time floats (one cell per element, hvcc's
cPack_onMessage). hvcc's quirks come with the text: `ctlin`'s argument cases, the channel outlet's `max 1` that fires even
when the channel filter drops the message, `pgmin`'s `+ 1`.

**Path.** A patch with a MIDI input object goes straight to the run-time control queue (§14), if no edge joins a signal and a
control object (else `MIDI_SIGNAL_REFUSAL`, row r54_01). There every `r` of a MIDI receiver name is a HOST receiver: one
dispatch target per name (`QTarget::host` = the name's hash, kept for the reference machine) reads the message header and
sends the payload atoms out of every receiver of the name, one arm per message kind it takes (docs/DESIGN-host-abi.md
sections 2 and 3). `pdlang_send` queues such a node for the name's type-4 descriptor entry, addressed by its index
(STATE-ABI.md "Host message input"). The pending-message proof treats a host target like
a delay's (any number may arrive), so a host body that schedules on a delay without clearing it first is refused as before.
Every patch without a MIDI input object keeps its path, IR and bytes; a host-less `r` elsewhere keeps section 20's rule.

**Measured.** The event list `crates/pdlang-codegen/testdata/midiin/midi_test_events.txt` (164 sends + `process
1024`) is extracted by compiling test_midi.cpp VERBATIM against a stub Heavy API, over the .mid that create_test_midi.cpp
writes (midifile @ 78a85f5: hvcc's checkout lacks the submodule). hvcc's C + test_midi.cpp verbatim (hvT) == hvcc's C +
`midi_hv_main.c` fed the list (hvN) on all 14. 13 vectors MATCH all 7 columns + ARM; test_midiin: hvN = hvE = pdlang = empty, golden 465 lines (oracle-blocked). Probes p54a (two notein),
p54b (`notein 1` channel filter -> `+ 100` / `sel 60`), p54c (host messages vs a `del` at one ts, a delayed send), p54d
(`touchin` -> `/ 3` -> `i`, floor and ceil) MATCH, goldens hand-written first and equal to hvcc's; n54 rejected.

**Honest limits.** Up to `--max-host-atoms` (4 by default) atoms per host message, `--max-host-pending` (256 by default)
pending (hvcc: any count, an 11 KB buffer); what a receiver takes beyond floats and a bang is `--host-atoms`' rule
(STATE-ABI.md "Host message input"). `@hv_param` / `@hv_event` / OWL receives and a MIDI patch coupled to the signal graph stay
refused here (sections 26 and 27). The MIDI OUTPUT objects (`noteout` ...) are lowered in §23. Only HV_SIMD_NONE timing (the
oracle's); a send from inside the print hook is not modelled. ARM: link only.

## 23. Host output and the MIDI output objects

Quotes (file:line, verbatim): `crates/pdlang-codegen/testdata/midiout/hvcc_quotes.txt` (the quotes checked against the checkout: 23 blocks, stale 0) and
`hvcc_gen_C.txt` (made by running hvcc: hvcc's generated message functions of test-noteout / test-ctlout-pack / test-pgmout, and the
diff of test_midi.cpp's and test_midi_out.cpp's `main`). Code: `crates/pdlang-control/src/control/` (`MIDI_OUT_CLASSES`,
`MIDI_OUT_SENDS`, `LIB_NOTEOUT` ... `LIB_POLYTOUCHOUT`, `host_send_of`, `QStmt::HostSend`, `QueuePlan::has_host_send`,
QSim's `s` branch, `MIDIOUT_REFUSAL`, `MIDI_OUT_SIGNAL_REFUSAL`, `HOST_SEND_SHAPE_REFUSAL`), `crates/pdlang-codegen/src/lower/` (the
`HostSend` codegen = the `pdlang_host_send` call). ABI: `docs/STATE-ABI.md` "Host output". Driver: `tests/tools/midi_vectors.py
--midi-out`, `tests/tools/midi_out_hv_main.c`, `tests/tools/pdlang_midi_shim.c`.

**What hvcc's test does** [D1]-[D5]. `tests/test_midi_out.py` has 14 methods over `tests/pd/midi_out/*.pd` (test_midiout
@SkipTest, no golden). Its runner `test_midi_out.cpp` has test_midi.cpp's `main` with ONE changed line: it sets a SEND hook
instead of a print hook (the two runners' `main` diffed), so the input events are section 22's committed list (`crates/pdlang-codegen/testdata/midiin/midi_test_events.txt`).
The hook switches on the send hash and prints fixed float indices with `%.0f` and the message ts in ms with `%.3f`.

**hvcc's semantics.** Each output object is its libs/pd abstraction [L1]-[L6]: `unpack` of the left inlet (a lone float
reaches only slice 0, [P4]), cold inlets into a `pack`, a loadbang-initialised channel `f \$k -> - 1 -> max` (so `noteout 3`
sends channel 2, no arg channel 0), `bendout`'s `+ 8192`, `pgmout`'s `- 1 -> max`, then `s __hv_<x>out @hv_param`. pd2hv
makes that an EXTERN send [P1]; its generated function calls the send hook synchronously with the message as it arrives
(the pack's, stamped with the incoming ts [G2]) and THEN the in-patch receivers of the name [G1]. Print and send hook are
both synchronous, so their lines interleave in dispatch order [G3].

**Built.** A patch with a MIDI input OR output object goes to the run-time control queue (§14, §22), decoupled from the
signal graph or refused (a patch with a MIDI input object keeps section 22's text). The output objects expand from their
VERBATIM text (`lib_template_opts`, `\$k` default 0) through the existing value-object expansion — no MIDI semantics
written by hand. `s <name> @hv_param` with `<name>` in `MIDI_OUT_SENDS` becomes `QStmt::HostSend { hash, floats }` (exactly
the pack's float count, else refused), emitted before the bus receivers of the name; the reference machine records it in
the same trace as prints (label `HOST_SEND_LABEL` + hash). Codegen: a stack `[n x float]` + `call @pdlang_host_send(ctx,
hash, ts, arr, n)`, the import declared on first use. A dac~-less patch whose only output is host sends renders silence
like any dac~-less patch; a dac~-less MIDI patch that fails its plan reports the control diagnostic (r55_01/03/04 are
such patches).

**Measured.** hvcc's own build: hvN = hvE = G on all 13 non-skipped vectors.
pdlang: all 13 MATCH natG natH wasmG wasmE wasmH + ARM link, on
the first run. Probes (goldens hand-written first): p55a (two outputs in one instant + a delayed host message), p55b (a
MIDI-output-only patch fed by loadbang and `del 2.5`: noteout's own loadbang, one canvas deeper, sets the channel first),
p55c (`bendout 3` between two prints), p55d (`r __hv_noteout` after the hook), p55e (corpus-errors r54_04, now lowered:
retired) MATCH, hvcc agreeing with every hand-written golden; n55 rejected. Every earlier module byte-identical; rc scan
26 changes = the 13 midi_out files x 2.

**Honest limits.** `midiout` refused (no oracle: @SkipTest, and it forwards any message). Only floats reach the hook, in
the libs' fixed counts; a user `s __hv_<x>out @hv_param` is lowered only with exactly that many floats. Other `@hv_param`
/ `@hv_event` sends (parameter outputs) stay refused. The test_midi_out.cpp VERBATIM build (an hvT column) was not run: the
hvcc checkout's midifile submodule is empty; the event list is shared with test_midi.cpp, whose verbatim run matched
(section 22), and the two mains differ only in the hook. HV_SIMD_NONE timing only; ARM link only (no hardware run).

## 24. Several `snapshot~`s, the sample-rate floor, the cyclone comparison / bitwise signal objects

hvcc's source was quoted verbatim, by file:line (the quotes checked against the checkout: 18 blocks, stale 0); hvcc's
generated C of test-lt-gt / test-bit-and / test-bit-not was read (made by running hvcc); hvcc's own result on all 13 vectors
(hvcc's native and emcc builds run on each): hvN = hvE = G on all 13 non-skipped; test_bit_shift @skip upstream. Code:
`crates/pdlang-codegen/src/lower/` (`CmpOp`, `cyclone_binop`, `Signal::Cmp` / `Signal::BitNot`, the per-sample loop over the snapshot
pairs), `crates/pdlang-control/src/control/` (`snapshot_signal_order`, `SigCtl::snaps`, `TAtom::Snap(k)`, `TAct::SnapArm(k)`,
`drop_cyclone_bitwise_messages`, `explore_timed` + `TIMED_SR_FLOOR_HZ`). Cells: `docs/STATE-ABI.md`, the paragraph on several `snapshot~`s and the sample-rate floor.

**hvcc.** The comparison spellings (`>~` `greaterthan~` ... `!=~` `notequals~`, bare or `cyclone/`) are PdBinopObject
binops [P1 P2]: HV_SIMD_NONE `(a OP b) ? 1.0f : 0.0f` [H1]. `bitand~` `bitor~` `bitxor~` `bitnot~` are libs/cyclone
abstractions [P3 L1-L4]: two `inlet~` (x order) into `__bit_and~f` / `__bit_or~f` / `__exc_or~f`, `(float)((int) a OP (int)
b)`, and `(float) ~((int) x)` [H2 H3]; their bodies read no creation arg, and a MESSAGE into their `inlet~` is built by the
generated C and sent nowhere (test-bit-and's `mode $1`, `hvcc_gen_C.txt`). Each `snapshot~` has its own sample slot [N1];
the `__hv_sample_f` calls run in hv2ir's signal order: for every leaf (no outgoing connection) in object order, a
post-order walk over its inlets' connections [N4-N6].

**Blockers found (measured on the base build, then bisected; the timed path's hidden reason read with a
temporary debug print, removed).** Every target was refused with the static text "`snapshot~` ... outside the static
loadbang schedule" because the timed path refused first:
1. lt-gt / lte-gte / eq-neq: "a loadbang / bng with an input" -- the fed `bng` was not observable: its walk went through
   the timed `sig~` into the signal graph. Fixed: the walk ends at a timed `sig~` (its value is an action).
2. the class: "`cyclone/lessthan~` ... is driven by" / the no-silent-drop check (§16). Fixed: `Signal::Cmp` / `Signal::BitNot`.
3. lt-gt / lte-gte / bit-* / exc-or: two `snapshot~`s (SIGCTL_MANY_REFUSAL). Fixed: several root `snapshot~`s.
4. lt-gt / lte-gte, after 1-3: the timed bound: 576 leaves. hvcc's `t_delays` alone lowers (its dels are
   scheduled in ms order); with two `snapshot~`s read at del times every `snapshot~` read (seq above every message) and
   every `+1 sample` output forks against each later del on a tie possible only below ~1 kHz. j30 (seven dels): > 1024.
5. bit-not / bit-and / bit-or / exc-or: not timed-eligible -- the `mode $1` message edge into the bitwise object (and,
   in bit-*, the `1` -> `vradio` chain feeding it). Fixed: `drop_cyclone_bitwise_messages`, as hvcc.

**What is lowered.**
- The cyclone classes in the signal walk: comparisons with the binop operand shapes (`f_` arg or `ff` two signals; an arg
  plus a signal into the right inlet keeps the binop refusal, which hvcc rejects too: r56_03), as `fcmp` (OGT OGE OLT OLE
  OEQ UNE) + select 1.0 / 0.0; bitwise as `fptosi` + `and` / `or` / `xor` / `not` + `sitofp` (0 fast-math, no kernel).
- A message into a bitwise object is dropped, and with it every message box / unnamed `vradio` / `hradio` whose only
  outputs led there (repeatedly). Any other patch is untouched (the function returns a clone).
- Several ROOT `snapshot~`s, ordered by `snapshot_signal_order` (hvcc's rule on the flattened patch: leaves in node order,
  parents by (inlet, connection order)). Each has its own pending read (`snap_pending` per node), its read node seq =
  `SNAP_SEQ + k` (k = its order), so equal-ts reads pop in signal order after every message, and each output is
  scheduled in that order (probe p56c: the `snapshot~` LATER in the file prints FIRST because its print is the first
  leaf; n56, the file-order golden, is rejected by hvcc and pdlang alike). A nested `snapshot~` next to another, and two
  `threshold~`s, keep the section 21 refusal (r56_02).
- The sample-rate floor: `explore_timed` runs the unchanged exploration; only if it is refused by the bound does it explore again with
  `r = sr / 1000 >= 8` (`R_FLOOR`, the start of `r_interval`): every tie or one-sample inversion feasible only below 8 kHz is
  decided as at 8 kHz. test-lt-gt: 576 leaves -> within 64, 792 bytes of ARM `.text` (30.5 kB if the bound were raised to
  1024 instead). j30, the 5-del bisect patches ctl5 / ctl7 / j30C now lower and MATCH hvcc. STATE-ABI states the contract.

**Measured.** The 7 targets MATCH all 7 columns + ARM on the first run;
probes p56a (arg vs signal right inlet, a message-driven `sig~` set at 0 and 1 ms), p56b
(bitwise on -3.7 / 6.9 / 1000000.5: -1, -5, 2, -1e+06, 1e+06), p56c (two `snapshot~`s per instant, six dels scheduled out of
ms order), p56d (retired r53_01) MATCH with hvN = hvE = G (goldens hand-written first), n56 rejected; j30 MATCH. compare-bin
and the rc scan = the set predicted before the run (14 rc changes: the 7 targets x 2). Unit tests: `cyclone_ops_three_snapshots_one_instant`
(JIT, 48 / 44.1 kHz, blocks 1024 and 1 / 7 / 64), `snapshot_signal_order_follows_leaves`, `nested_second_snapshot_refused`,
`b62_floor_only_when_unrestricted_tree_is_too_large`, `cyclone_bitwise_messages_dropped`.

**Honest limits.** The int conversion of the bitwise ops is `fptosi`: outside the i32 range it is UB in hvcc's C and poison
in LLVM (not probed, not modelled). Bitwise objects with creation args are refused although hvcc ignores the args (r56_01,
hvcc prints `X: 5`: the smallest next step). Several `snapshot~`s only on the root canvas. Below 8 kHz a floor plan may
order tie-only events differently from hvcc (documented). HV_SIMD_NONE only (hvcc's SSE / AVX legs, which the upstream test
also asserts on x86, return all-ones masks and round the `snapshot~` time to 4 samples: not reproduced, as every control
row). The transcendental cyclone vectors (atan2, sinx / cosx / tanx families, poltocar_cartopol) and test_bitsafe were
refused with the class named here; both are lowered now (§25). ARM: link only.

## 25. The cyclone transcendental signal objects and the comparison-inlet `var`

hvcc's source was quoted verbatim, by file:line (the quotes checked against the checkout: 41 blocks, stale 0, committed
before any implementation); hvcc's generated C of test-atan2 / test-poltocar-cartopol was read (made by running hvcc);
hvcc's own result: hvN = hvE = G on all 13 non-skipped vectors, the 5 targets included. Code:
`crates/pdlang-codegen/src/lower/` (`UnOp::Sin` .. `UnOp::Atanh`, `UnOp::Bitsafe`, `cyclone_unop`, `is_cyclone_trig2`, `Signal::Atan2`,
`libm_call_f32`, the resolve arm after `bitnot~`), `crates/pdlang-control/src/control/` (`insert_cyclone_cmp_vars`, called in
`lower::build_graph_module` after `drop_cyclone_bitwise_messages`).

**hvcc.** Each one-inlet class is a libs/cyclone abstraction `inlet~ -> pd @hv_obj __<op>~f -> outlet~` [L1-L12]; `asin~`
`acos~` `acosh~` `atanh~` add `pd @hv_obj __bitsafe~f` after the op. `atan2~` passes its left `inlet~` to `__atan2~f` inlet 0
[L13]. `poltocar~` = `(a * __cos~f(p), a * __sin~f(p))`, `cartopol~` = `(__sqrt~f(re*re + im*im), __atan2~f(im, re))` [L14 L15];
hvcc's generated C fuses cartopol's `*~ re re` (on the `+~`'s inlet 0) into `__hv_fma_f(re, re, im*im)`. HV_SIMD_NONE of every
op is the libm float function (`hv_sin_f` = `sinf` ... `hv_atan2_f` = `atan2f`, HvUtils.h:238-250 [U1]): hvcc uses NO
approximation for any of them (cyclone's `__cos~f` is `cosf`, unlike vanilla `cos~`'s polynomial). `__bitsafe~f` NONE:
`isnan(x) || isinf(x) ? 0.0f : x` [H15]. pd2hv finds a bare name in libs/cyclone (no libs/pd / libs/else file of these names)
and `cyclone/<name>` through libs/<sub> [P3].

**What is lowered.** Each op is ONE call to the target's libm function (`libm_call_f32`: external `sinf` ... `atan2f`,
`nobuiltin` at the call site, so LLVM never folds it with the host's maths): glibc native, wasi-libc
wasm, newlib on ARM, as hvcc's own builds link. `__bitsafe~f` = `fabs(x) < +inf ? x : +0.0` (fcmp olt + select: false exactly
for NaN and +-inf). `poltocar~` / `cartopol~` are built from existing nodes (`Mul`, `Fma`, `Unary(Sqrt)`) with internal memo
keys `unop_abs_key(node, j)`; outlet 1 is memoised under `cfilt_out1_key(node)` (as cpole~). Refused, positioned, naming the
cause (hvcc accepts each): a creation arg (r57_01, the bodies read no `$N`), an unconnected `inlet~` (r57_02, hvcc's zero
buffer), an edge into a missing inlet or from a missing outlet. No new ctx state (every op is stateless).

**The comparison-inlet `var`.** pd2hv `PdBinopObject.validate_configuration` [P2] inserts a `var` (`sig~ 0`) into a binop inlet fed only by
control (left always, right only without an arg) and re-points those control connections at it. `insert_cyclone_cmp_vars`
does exactly that for the cyclone COMPARISON binops (not the bitwise abstractions, whose messages are dropped, §24): the new
`sig~` takes the next free node index (pd2hv appends it) and its binop's nesting entry; the re-pointed edges keep their place
in the edge list (only `sig~` var writes move, which take effect at the next sample in either order). j38
MATCHES 7/7 + ARM. NOT done: the same insertion for VANILLA binops (`*~ 2` with a control-only left inlet is still refused
with the text "`snapshot~` ... outside the static loadbang schedule"; hvcc ACCEPTS it, `M: 6`: r57_03). An unconnected comparison inlet (pd2hv's `var 0` with no input) stays refused.

**Libm bar.** Not needed: the 5 targets and every probe print line-exact on all 7 columns. hvcc and pdlang call the same libm
functions and print with `%g` (6 digits), so no `libm` row exists and none was added to the runner (CHARTER C1: the bar is
added by the first row that needs it). No glibc vs wasi-libc vs emcc difference was met on any printed value.

**Measured:** the 5 targets MATCH all 7 columns + ARM on their first run;
j38 MATCH; p57a (atan2~ four quadrants + (0, 0)), p57b (acosh~ 0.5 /
atanh~ 2 = NaN and atanh~ 1 = inf -> 0 through `__bitsafe~f`, atan2~ (-0, -0) = -pi, asinh~ 0.5; five `snapshot~`s in one
instant), p57c (cartopol~ + poltocar~ both outlets in one instant, twice), p57d (`lessthaneq~ 2.5` with a control-only left
inlet) MATCH with hvN = hvE = G, goldens hand-written first; n57 (cosx~ 0.25 with vanilla cos~'s value 0) rejected. compare-bin
and the rc scan = the set predicted before the run (10 rc changes: the 5 targets x 2). Unit tests: `cyclone_trig_libm_calls_ir_shape`,
`cyclone_atan2_cartopol_poltocar_ir_shape`, `cyclone_trig_refusals`, `cyclone_trig_six_snapshots_one_instant` (JIT, 48 /
44.1 kHz, blocks 1024 and 1 / 7 / 64), `control_only_comparison_inlets_get_a_sig`, `signal_fed_or_absent_inlets_unchanged`.

**Honest limits.** HV_SIMD_NONE only (hvcc's SSE / AVX / NEON forms of every op but `__cos~f` / `__sqrt~f` are
`hv_assert(0)` stubs [H2-H13 H15]; those legs are not reproduced, as for every control row). The libm agreement is measured only at `%g` precision on the probed values; a 1-ulp libm difference
between targets would be invisible to these rows (not characterised: none was observed). ARM: link only (newlib's libm is not
executed, R15). test_bitsafe (`expr~ log(-1)` and `expr~ atanh(1)` into `cyclone/bitsafe~`) passes: hvcc mode lowers `bitsafe~` /
`cyclone/bitsafe~` as libs/cyclone/bitsafe~.pd's one op, `__bitsafe~f` (`lower/resolve.rs` `cyclone_un`); libpd / pdlang mode
keep it refused.

## 26. Host parameters: `@hv_param` / `@hv_event` / `@raw` / `@owl` receives and sends, the descriptor

Quotes (file:line, verbatim): `crates/pdlang-codegen/testdata/hvparam/hvcc_quotes.txt` (the quotes checked against the checkout: 24 blocks, stale 0; blocks
[V6] [V7] were added after the first oracle run, see below). hvcc's own result on the targets and the generated C of two
probes (an extern receive, an extern send): `hvcc_gen_C.txt` (made by running hvcc). Code: `crates/pdlang-control/src/control/` (`ExternKind`,
`ExternAttrs`, `extern_decl`, `parse_pd_raw_args`, `host_params`, `HostParam`, `param_info_lines`, `has_host_param`,
`qbus_name`, the routing in `build_on_stack`, `build_queue`'s host targets / `param_send`, QSim's `s` branch,
PARAM_SIGNAL_REFUSAL / PARAM_SHAPE_REFUSAL / PARAM_SEND_SHAPE_REFUSAL), `crates/pdlang-codegen/src/lower/` (`build_param_info` =
`pdlang_param_info`), `crates/pdlang-driver/src/lib.rs` (`pdlang dev param-info`). ABI: `docs/STATE-ABI.md` "Host parameters". Oracle:
`tests/tools/param_vectors.py`, `tests/tools/param_hv_main.c`, `tests/tools/pdlang_param_shim.c`.

**hvcc's semantics** (quoted). pd2hv decides the extern per object ([P1] [P3] [P5]: the attribute walk, the range ERROR,
`replace_owl`, the `@raw` numbers and keys, default = (max - min) / 2, no range check on `@raw`); hv2ir REMOVES a receive with
no outgoing and a send with no incoming connection ([V6] [V7]), then applies the name rule ([V1] [V2]) and groups the
receives of one name ([V3]: one kind, one attribute dict); the hvcc stage checks capitals per list ([C1]) and builds the in /
out lists ([C2]); ir2c lists the receivers in key order in getParameterInfo ([G1] [G4]) and the sends only in its header enums
([G5]); an extern send calls the send hook first ([G2]); the constructor sends no default ([G3]); a host message is queued
with `blockStart + delay` ([H4], as in section 22).

**Built.** A patch with a parameter-path extern goes to the run-time queue path (§14, §22), decoupled from the signal graph or
refused (PARAM_SIGNAL_REFUSAL). hvcc's own errors on the declarations come first, as hvcc's cause (`HVCC_REJECTS`); every
shape whose hvcc result pdlang cannot reproduce exactly is refused with that cause (PARAM_SHAPE_REFUSAL: a non-numeric attribute
hvcc only warns about, a Python-set-order-dependent `@raw` combination, a non-finite value, ...). In the queue: every extern
receive name is a host receiver (one target per name, its arms the floats up to `--max-host-atoms` and a bang, and the
`--host-atoms` kinds beyond them); every extern send becomes `QStmt::HostSend` (1..=4 floats, or no atom for a bang) before its
bus receivers; the plan carries the descriptor (`QueuePlan::params`) that lower emits as `pdlang_param_info` (a patch without
one gets the stub of 0 entries). Every patch without such an extern is unchanged (compare-bin
0 differing on all three corpora, rc scan 0 changes, as predicted before the run).

**Measured.** Probes p58a-f (goldens hand-written from the quotes, committed before
any run): PASS all 7 trace columns + ARM + the three descriptor columns, hvcc's own build agreeing with every golden; n58
rejected. HeavyTest.pd and witch-template.pd (verbatim): descriptors equal hvcc's field by field; both refused with
PARAM_SIGNAL_REFUSAL (parameters drive `*~` / `osc~`), witch-template also needs `adc~` (section 29). test_extern_names_capitals:
hvcc REJECTS it (hvcc stage), pdlang refuses with the same cause; it stays an expect-error row. The first oracle run found that
hvcc drops unconnected externs (witch-template's `Button1` / `Button4`): [V6] [V7] were quoted then and the rule implemented;
probe p58f covers it.

**Honest limits.** Control-only patches (the OWL path's real shape, a parameter driving the signal graph, is the next step);
floats or a bang to the host (no symbol), and from it what "Host message input" lists (STATE-ABI.md); hvcc's warnings (a removed unconnected extern, a non-numeric attribute)
are not printed by pdlang; the float attributes go through `c_float_literal` (token -> f64 -> shortest repr -> f32 parse), the
same pipeline as hvcc's (token -> Python float -> repr -> C float literal), so equal by construction (and measured equal on
every value tested). HV_SIMD_NONE timing only; ARM: link only.

## 27. A run-time control value driving the signal graph; the vanilla-binop `var`

As built and measured:

1. **Front end (pd2hv, before the control layer and the signal walk): `control::insert_binop_vars`.** For the vanilla
   signal binops `+~ -~ *~ /~ max~ min~ pow~` ([P1]): a LEFT inlet fed only by control -> a `sig~ 0` (pd2hv's heavy `var
   0`, [P2] — the same `var` a user `sig~` is, [P3]); a RIGHT inlet of an arg-less binop fed only by control -> `sig~ 0`; a
   RIGHT inlet of a one-numeric-arg binop fed only by control, with a signal on the left -> `sig~ <arg>` and the arg removed
   (hv2ir `fc` = `__mul~f` + `__var~f` k = arg, [V2]); an arg-less `+~` / `-~` with NOTHING on the right -> arg 0 (pd2hv's
   k = 0.0, hv2ir's `f_` identity: one left connection passes through, several become `__add~f(c0, rest)`, which pdlang
   already models for `+~ 0`, section "InletOrder" of lower). Re-pointed control connections are APPENDED to the edge list
   (pd2hv appends the new connection and removes the old, [P2]); that is why hvcc's HeavyTest calls `s Send1` BEFORE the var
   although the patch connects `*~` first (hvcc_gen_C.txt). Mixed (signal + control) inlets, unconnected inlets and
   non-numeric args are left as they were. Section 25's cyclone insertion keeps edges in place.
2. **Static path.** A loadbang-time message into such a var is the static schedule's message-driven `sig~` (CtlOp::SigSet):
   r57_03 (`3` -> vanilla `*~ 2` -> `snapshot~` after `del 1`) lowers and prints hvcc's `M: 6` at 1.021 ms.
3. **Run-time queue path.** A host-parameter patch is accepted when every control -> signal edge goes into a queue signal
   target (`q_sig_target`: a `sig~` with control on inlet 0 only, or an `osc~` with control and no signal on its frequency
   inlet) and no signal -> control edge exists (`param_coupling_ok`); else section 26's PARAM_SIGNAL_REFUSAL, or
   MIXED_INLET_REFUSAL (hvcc's own cause, it rejects a mixed binop inlet). `build_queue` allocates each target's state cell
   first; `QSim` lowers a float into a sig~ as `QStmt::Store(cell, v)` ([S1]; a bang / symbol is ignored) and into an
   osc~'s frequency inlet as `QStmt::SetInc { cell, f }` (`(int32)(f * (2^32 / sr))`, double product, run-time sr, [S3]);
   a message into an osc~'s phase inlet sets its phase cells (Rule E below; r59_01 is the row `hvph_r59_01_param_to_osc_phase`
   of `tests/cases/hvphase.mk`). `ControlPlan.sigs` /
   `.oscs` list the targets so the signal walk treats them as message-driven (`Signal::Ctl`); a bare queue-driven `osc~`
   starts at frequency 0 (hvcc's `sPhasor_k_init(.., 0.0f, ..)`; the static path keeps its "no numeric freq arg" refusal).
4. **lower.** The cells live in the queue block (STATE-ABI "Run-time control into the signal graph"); `pdlang_init` writes
   each osc~ cell's initial increment; the per-sample loop reads every sig~ / osc~ cell right after `pdlang_q_run` ([Q2]).
5. **Run-time `pow`.** The queue evaluates `pow` (HvControlBinop.c:57 `(f > 0) ? powf(f, k) : 0`, a nobuiltin libm `powf`
   call), so `mtof` (libs/pd/mtof.pd) works on a run-time value (p59e: 60 -> 261.626, audio inf dB native and wasm:
   glibc / wasi-libc `powf` agreed with hvcc's on every value probed). q46_r06 (metro counter -> `pow 2`) is retired.
   QUEUE_BINOP_REFUSAL's text does not change although `pow` is evaluated.
6. **Oracle.** `param_vectors.py --probe-audio`: the same event list into hvcc native gcc HV_SIMD_NONE and emcc and into
   pdlang native and wasm, every hook silent, the `dac~` output as raw f32 (`audio` argv mode of `param_hv_main.c` /
   `pdlang_param_shim.c`); `aN` / `aW` = snr_cluster vs hvcc native / emcc (C1 bar 90 dB), `aG` = a hand-written audio spot
   golden (`<stem>.audio.txt`: `val` f32-exact, `eq` / `ne` bit comparisons) on hvcc native AND pdlang native.
8. **Not done / limits.** HV_SIMD_NONE only (hvcc's SIMD var ramps `sVarf_update` step/reverse are not modelled); an
   osc~ phase message from the queue; `phasor~` / `line~` / other signal objects driven by the queue; signal -> control on
   the queue (snapshot~, r59_05); MIDI patches coupled to the signal graph (r54_01, unchanged path); run-time `mod` and
   control unops (`sin`, ...); the static path's bare message-driven `osc~`; ARM link only (R15).
9. **A list into the main inlet of a class without a list method (libpd / pdlang).** No multi-inlet
   `CLASS_MAINSIGNALIN` class but `biquad~` (whose list is its coefficients) has a list method, nor have the control
   classes `swap` / `fswap`, `int` / `i`, `moses` and `metro`, so Pd's `pd_defaultlist` hands a list to `obj_list`
   (src/m_obj.c:296-315), which sends atoms 2.. to inlets 1.. in order, then atom 1 to the main inlet, the atoms past the
   last inlet dropped. `spread_main_lists` (`control/desugar/mainlist.rs`), the first step of `drop_plain_inlet_messages`
   (so no later float is dropped with a first one a signal hides) and of `insert_binop_vars`, does it with hidden boxes.
   For `expr~` and `fexpr~`, whose inlet count is their text's, `pd_sig_expr_inlets` (`lower/sigexpr/inlets.rs`) calls
   the same `spread_lists` before it puts a `sig~` in front of an inlet. The other control classes (`float`, `clip`,
   `random`, `line`, `pipe`, the binops, ...) lower their lists themselves.
   - **Numbers only.** An `unpack f f ...` (one outlet per inlet) takes the edge's place, outlet k into inlet k, and no
     outlet goes into a signal inlet a signal feeds (Pd sets a scalar there it does not read). Each class's own lowering
     then reads its inlets' floats.
   - **A symbol atom** at a place of every list (`300 foo`): that outlet is an `s` and leads to a post of Pd's line
     (`inlet: expected 'float' but got 'symbol'`, for the main inlet `osc~: no method for 'symbol'`).
   - **A list and another selector from one source** (`clear, 0 2000`, or both through one receive): a `route` of the
     selectors in front of the `unpack`. `clear` goes through a `[clear(` of its own, `ft1` into the inlet whose method
     it is, a word the class has no method for to a post of Pd's line; any other method (`set`) stays on the source's own
     edge, with atom 1, and the `unpack` then feeds inlets 1.. alone. A method of `fexpr~` goes through a `[list prepend
     <method>]` -> `[list trim]`, which the box's lowering refuses by name.
   - **A control class** never keeps the source's own edge: `metro` would start on atom 1 before its new interval is set.
     Where the source may send a bang, `bang` is a selector of the `route`, straight into the main inlet (the `unpack`
     sends nothing for one), or into a post for `moses`, which has no bang method. `metro`'s `stop` goes through a
     `[stop(`, its `ft1` into inlet 1, and `int`'s `send` through a `[list prepend send]` -> `[list trim]`.
   - **A source that may send a word whose name is not in the patch** (a line of `text sequence`, a `makefilename`'s name
     through `[$1 3(`): the `route` also names `list` and `float`, and only those two outlets feed the `unpack`, so the
     word's atoms do not set the inlets. The last outlet of a signal object or `int` posts `<class>: no method for the
     message`, where Pd names the word.

   What an outlet may send is read from the patch by a walk back from the edge (`Walk`, a least fixpoint, so a cycle of
   boxes ends it): a set of shapes, each a selector and its atoms, a number or a symbol with its name where the patch
   holds it. It reads message boxes (a `$k` is atom `k` of each message that reaches the box, so a name there becomes the
   selector), `;` parts and their receives, `s` / `r`, every type of `t`, `pack` (a symbol slot holds what its inlet got),
   `unpack`, `symbol` (a selector's own name for a message without a symbol), `makefilename`, `list ...`, `sel`,
   `spigot`, `route` (with symbol arguments it matches selectors only; what is left of a list led by a symbol is that
   word's message), `listbox` (its names included), `array get`, `text get` and `text sequence` (the lines of a `text
   define -k` the patch does not write), sub-patch ports, and a C external by its descriptor. An outlet of more than 256
   shapes keeps no name (`MAX_NAMED`), so that a loop that builds lists ends. A source that sends single floats and bangs
   only keeps its edge, and so its IR. Measured vs libpd in both pd modes, `inf` = bit-exact audio, every trace the same:

   | Class | message box | `;` + `r` | `s` + `r` | `t l` | `t a` | `list` | `spigot` | `pack` |
   |---|---|---|---|---|---|---|---|---|
   | `+~ -~ *~ /~ max~ min~ pow~`, `log~`, `dac~` | inf | inf | inf | inf | inf | inf | inf | inf |
   | `osc~ phasor~ tabosc4~` | inf | inf | inf | inf | inf | inf | inf | inf |
   | `lop~ hip~ bp~ vcf~ slop~ clip~` | inf | inf | inf | inf | inf | inf | inf | inf |
   | `rpole~ rzero~ rzero_rev~ cpole~ czero~ czero_rev~` | inf | inf | inf | inf | inf | inf | inf | inf |
   | `samphold~ tabread4~ fft~ ifft~` | inf | inf | inf | inf | inf | inf | inf | inf |
   | `rifft~` (libpd / pdlang mode), dB | 324 / 148 | 324 / 148 | 324 / 148 | 324 / 148 | 324 / 148 | 324 / 148 | 324 / 148 | 324 / 148 |
   | `framp~`, dB | 148 | 148 | 148 | 148 | 148 | 148 | 148 | 148 |
   | `expr~ fexpr~` | inf | inf | inf | inf | inf | inf | inf | inf |
   | `swap int moses metro` | inf | inf | inf | inf | inf | inf | inf | inf |
   | cyclone `>~ <~ >=~ <=~ ==~ !=~` | same IR | same IR | same IR | same IR | same IR | same IR | same IR | same IR |
   | `threshold~` | refused | refused | refused | refused | refused | refused | refused | refused |

   A message box `loadbang` fires gives the same for the last three built rows. "Same IR": the oracle does not run
   cyclone's C for the comparisons, so the check is that the list compiles to the IR of the same patch with an
   `[unpack f f]` written in front of the box.

   The refusals: `threshold~`, and a `set` beside a list into `tabread4~`, "a control edge into a signal object the queue
   does not drive: `<source>` -> `<box>`"; a method of `fexpr~` beside a list, "a message connection into inlet 0 ... is
   not built"; `metro`'s `tempo`, as without a list, "a `tempo` message ... is not supported"; `clear` and
   a list from one source into `lop~`, whose cutoff the list then drives, "`clear` with a signal cutoff is not
   supported"; `set` and a list into `slop~`, "the `set` message is not lowered"; a list whose length `list append`'s
   right inlet sets at run time, and a list with a symbol `pack` stores at run time, by those boxes' own texts; an
   argument-less `log~` with a signal on its value inlet, by name.

   **A list the host sends** (`pdlang_send` with several atoms) enters at a receive, so at `--host-atoms=all` a receive
   the host can address counts as a source of lists of 2 to `--max-host-atoms` numbers (`Walk::with_host_lists`), and of
   that many floats behind each selector a `route` straight after it names (`foo 300 0.25` into `[route foo]`). Such a
   receive is one `plain_host_recvs_all` returns (`--host-receive`, `--host-receive-all`, a value GUI's; one the patch
   sends to as well) or one with an extern attribute (`@hv_param`, ...). A receive that is not exposed keeps its edge
   and its IR. `post_unknown_messages` does not count these lists.
   - **Exact** (rows `p392h_*`, both pd modes, audio and prints; `rifft~` 328 / 143 dB, its own rounding): every class
     of the table above but the comparisons (spread too, but no oracle runs them) and `threshold~`, through `t`,
     `spigot`, `route` and `list split`, and beside a signal on the main inlet. In a `block~` region: `lop~`, `hip~`,
     `bp~`, `vcf~`, `rpole~`, `rzero~`, `rzero_rev~`, `slop~` and `expr~`; a class whose main inlet takes no float in a
     region stays refused. A float from a receive beside a signal, and a root `tabread4~`'s index, are built by the same
     `unpack`.
   - **Kept as it was, with an `ignored-signal-message` warning that names the box** (`beside_a_list`): `lop~` when
     `clear` also reaches its main inlet, whose lowering takes no `clear` once the cutoff inlet is fed, in a region or
     not; and `fexpr~` when one of its methods comes from the same source. The main inlet takes the list's first float
     and the others are lost. The spread form would be refused, and these patches build without it.
   - **`--host-atoms=float` spreads nothing and warns of nothing**: it asks for the smallest object, for a host that
     sends single floats. `pdlang_send` still takes a list there, whose floats after the first are lost at such an inlet;
     an `[unpack f f]` written in the patch keeps them (`p392h_float`).
   - **Cost.** Of about 3,000 repository patches, 120 change their IR in each pd mode, each with a host receive that leads
     to such an inlet, and none in hvcc mode. `.text` at `-Os --host-receive-all` (x86_64, libpd mode): 105 of them
     shrink (median of the 120: 2.2 KB less), 14 grow, at most by 1.3 KB (a receive into `int`). With
     `--host-atoms=float` none changes size.

   Not exact in the console alone: the host's bang into a signal object, for which Pd posts `<class>: no method for
   'bang'` and pdlang nothing.

   Not exact in the console alone, audio and prints being Pd's: a symbol that only some of a source's lists have at a
   place (`list foo 3, 4`) into `int` or a signal object posts `unpack: type mismatch` for Pd's `int: no method for
   'symbol'`.

   **A message a control class has no method for** is Pd's console line and nothing else (`post_unknown_messages`, the
   first half of `spread_main_lists`). A hidden `route` of the selectors the source may send and the inlet does not take
   stands in the edge's place and leads each to a post; its last outlet passes every other message on. `checked_class` is
   the table of the classes, their methods and their inlets' types. Four rules:
   - The main inlet posts `<class>: no method for '<selector>'` (src/m_class.c `pd_defaultanything`).
   - A float inlet made by `floatinlet_new` posts `inlet: expected 'float' but got '<selector>'` (src/m_obj.c
     `inlet_wrong`), for a list and a bang too. One that calls a method (`ft1` of `metro`, `delay` and `line`) takes a
     list's first atom. `timer`'s takes a bang alone.
   - A symbol runs the list method of two classes: `pipe`'s float slot reads it as 0, and `expr` posts `expr: type
     mismatch for inlet 1` and evaluates.
   - A bang the host may send into a float inlet gets no post, so that a plain receive costs no box; `delay`'s own
     lowering posts `symbol`, so an edge that brings no other word stays.

   **A word made in the patch** is such a message under its name: the `bar 3` a `route a` makes of `a bar 3`, `list foo 3`
   through `list trim`, `[$1 3(` given `symbol foo`. `bang`, `float`, `symbol` and `list` made so are Pd's own selectors.
   A `$k` inside a longer name (`[st$1(`) makes a name known in the patch when atom `k` is a known symbol (`$0` is 0), and
   one made at run time when it is a number (`[x$1 3(` given `5`) or a name not known.
   Where the name is made at run time, the `route` names the class's methods (each led to the box by an arm of its own,
   `Checked::method`) and Pd's own selectors, and its last outlet leads to `[symbol]` -> `[makefilename <class>: no method
   for '%s']` -> the post, so the line carries the name. Into a signal object of `main_list_inlets` such a word, from any
   box but a plain message box, takes the `route` of `spread_lists` to its post, which the static schedule builds too;
   `sig~` keeps its refusal there and `line~` has no post.

   **A list led by a symbol** (`list foo 3`) is Pd's `obj_list`: atoms 2.. set inlets 1.., then atom 1 is a `symbol`
   message, for most classes `<class>: no method for 'symbol'` (`Checked::headed`: an `unpack` of the list's types, its
   first outlet to the post; beside lists led by a number, a `route` splits the two).

   Measured vs libpd in both pd modes, each cell through a message box, a `[t a]` and a loadbang with no receive in the
   patch (`exact` = audio, prints and posts; `-` = the box has no such inlet or it is not of this kind):

   | Class | `foo 3` | `symbol abc` | inlet 1: `2 60` | inlet 1: `foo 3` | inlet 1: `symbol abc` | inlet 1: bang |
   |---|---|---|---|---|---|---|
   | binops, `clip`, `swap`, `moses`, `random`, `spigot` | exact | exact | exact | exact | exact | exact |
   | `metro`, `delay`, `line`, `timer`, `pipe`, `expr` | exact | exact | exact | exact | exact | exact |
   | `makenote`, `stripnote`, `poly`, `bag` | exact | exact | exact | exact | exact | exact |
   | `float`, `int`, `pack` | exact | exact | exact | exact | exact | exact |
   | unary maths, `change`, `value`, `tgl` | exact | exact | - | - | - | - |
   | `select` | exact | exact | exact (1) | exact (1) | exact (1) | exact (1) |
   | `unpack` | exact (2) | exact (2) | - | - | - | - |

   (1), (2): refused where a loadbang alone fires the box, as the run-time queue has the post and the static schedule does
   not: "... into the right inlet of `sel` is not modelled by the static loadbang schedule", "a message into `unpack` with
   an atom of another type than its slot".

   A word made in the patch, vs libpd in both pd modes: out of `route`, `list trim` and `[$1 3(`, alone and beside a float
   or a second word, into inlets 0 and 1 of all these classes, 279 of 280 cells exact and one a console line (`timer`, the
   last item below). Out of the other sources, into `+`, `metro`, `stripnote`, `swap` and `makenote`, inlets 0 and 1:

   | Source of the word | Result |
   |---|---|
   | `symbol`, `makefilename`, `list store`, `list split`, `list prepend foo`, `text get`, `s` / `r`, a `route`'s last outlet | exact |
   | `[$1 3 4(` given `symbol list`, `[$1 3(` given `symbol float`, `[$1 9(` given a number | exact |
   | a `$k` inside the name (`x$1 3`, `st$1`, `$1-a 3`, `p$1-$2 3`, `x$0 3`), out of the box or a `;` part; also into `change`, `line` | exact |
   | a line of `text sequence` | exact; into `metro`'s right inlet the console line differs |
   | `bang~` through a `spigot` | exact into inlet 0; into inlet 1 no post |
   | `pack s 3` or `list prepend`'s right inlet, through `list trim` | not built, by the `list` box's text |

   Not exact:
   - A selector with a `$1` inside its name from a message without that atom (a bang into `[x$1 3(`, so a host receive
     straight into the box too, as the host may send a bang): refused at the message box, "`$1` beyond the incoming
     0-atom message"; Pd posts `x$1: argument number out of range` and sends the name as written. A made name that keeps
     a `$` (`a$b$1`) is refused by name.
   - A symbol `pack` stores, or a word into `list prepend`'s right inlet, through `list trim`: the run-time queue does not
     lower the `list` box ("a run-time symbol ... into this object", "a run-time right inlet is not lowered"). An error for
     a patch with a `metro`; else the `unsent-receive` warning carries the text and the receive never fires. So is a list
     led by a symbol beside a number into `float`.
   - `text get` of a text the patch writes, through `list trim`: refused by name.
   - A run-time name that is a method with no arm: `tempo`, `timer`'s `bang2`, `poly`'s `resize` and `steal`, `bag`'s
     `count` and `unique`, `value`'s `send` and `symbol2`, `expr`'s `version`, `tgl`'s other than `set`. It is posted as
     `no method for` that name and does nothing, where Pd runs it (or posts `bad arguments for message 'tempo'`).
   - A bang from a signal object (`bang~`, `tabplay~`'s right outlet) into a float inlet: no post, the values are Pd's.
   - `value`'s `symbol2` (renames the box) and `send`: refused by name from a loadbang; from a host receive the
     `unsent-receive` warning carries the same text and the receive never fires.
   - In the console alone: a one-symbol list into a float inlet (`symbol abc` through `[t l]`) posts `got 'symbol'` for
     Pd's `got 'list'`, and into the right inlet of `metro` or `delay` for Pd's `bad arguments for message 'ft1' to object
     'metro'`, where a list led by a symbol posts `unpack: type mismatch`. A lone float into `timer`'s main inlet: no post,
     where Pd has `timer: no method for 'float'`.

   Rows: tests/cases/mainlist.mk (`p387_*`, `p388_*`), tests/cases/ctlwords.mk (`p389_*`, `p390_*`, `p391w_*`) and
   tests/cases/mainsig.mk `pms_k_list` .. `pms_r_pack`; unit tests: `desugar/mainlist_tests.rs` and `lower/sigexpr/inlets_tests.rs`.

## 28. Run-time control into the signal graph without a host parameter; every control binop / unop on the run-time queue

Quotes (regenerating, stale 0): `crates/pdlang-codegen/testdata/queueops/hvcc_quotes.txt` ([B1] [B2] HvControlBinop.c, [U1]
HvControlUnop.c, [H1] HvUtils.h's libm macros, [M1]-[M5] pd2hv / hv2ir / ir2c name maps, [L1]-[L8] the libs/pd unop
abstractions, [X1] every hv2ir / ir2c line that mentions an extern); hvcc's own C of witch-template.pd, j44 and j44b:
`hvcc_gen_C.txt` (made by running hvcc).

1. **(a) No host parameter needed.** hvcc lowers a signal-coupled control path the same with or without an extern
   receive: [X1] shows every extern-dependent line is receive / send / table / metadata code, and the generated C of j44
   (no extern) vs j44b (+ one connected `r Dummy @hv_param`), with object ids collapsed and lines sorted, differs only by
   the Dummy receiver's switch case, its descriptor entry, `getParameterInfo`'s count and a buffer-register renaming in
   `process()`. pdlang: a patch with no extern / MIDI object that the STATIC path refuses with its runtime-timed text
   (`STATIC_RUNTIME_TIMED_REFUSAL`: `metro` / `pipe` / `timer` ...), that the timed path cannot take (its control part is
   coupled to the signal graph), and whose every coupling is a section 27 queue target (`coupled_queue_eligible` =
   `param_coupling_ok` + no mixed binop inlet) is built by `build_queue` exactly as a host-parameter patch
   (`queue_plan_with_signal_cells`). A queue refusal appends its cause after the static text (section 14's pattern,
   r60_01: an osc~ phase message); any other queue error keeps the static text. A patch the static path lowers, or that it
   refuses for another reason, never reaches the branch (compare-bin: 0 differing).
2. **(b) The run-time binops** (`rt_binop`, lower `bin`), [B1] op for op: `div` (libs/pd/div.pd, the stateful
   `__intdiv`), `%` / `mod` (`__bimod` / `__unimod`: C `%` truncates, `mod` adds `|k|` to a negative remainder, `mod`'s 0
   test is on the FLOAT k), `<< >> & |` on int casts, `&& ||` on `== 0.0f`, `atan2` (`(f == 0 && k == 0) ? 0 :
   atan2f`, a nobuiltin libm call). hvcc's `(int) x` is C's conversion (UB out of range); the IR uses LLVM's defined
   `llvm.fptosi.sat.i32.f32` (NaN -> 0, saturating = wasm's non-trapping conversion the emcc oracle uses; x86 gcc gives
   INT_MIN there -- such a row has no valid oracle). No `sdiv` / `srem` by 0 or -1 is emitted: `ik == 0` gives 0 as hvcc;
   `INT_MIN / -1` (a SIGFPE in hvcc native) gives the wrapping negation; `mod k` with 0 < |k| < 1 (hvcc divides by
   `(int) k` = 0: a trap) gives 0. Shift counts use their low 5 bits (x86 / wasm; ARM's low byte differs, R15).
   A constant operand pair is still folded by `binop_eval` with its refusals (unchanged).
3. **(b) The run-time unops** (`QE::Un`, `rt_unop`, lower `un`), [U1] + [H1]: `sin cos tan atan exp log` are
   nobuiltin calls to the target libm's `sinf cosf tanf atanf expf logf` (the functions hvcc's C calls), `abs sqrt
   floor ceil` the IEEE-exact LLVM intrinsics, `log2` / `log10` = hvcc's f32 literal times `logf`, `sqrt` / `log*` of
   x <= 0 = 0, `exp` = `fminf(x, 87.3365f)` (a list's element 1 replaces the clamp, [L6]) then `expf`, `wrap` = `x -
   floorf(x)` ([L5]). The other HLangUnop names (asin, sinh, ...) are reachable only as an `@hv_obj <name>` sub-patch,
   which pdlang's front end lowers only for log2 / log10 (unchanged). No libm bar needed: hvcc calls the same libm.
4. **lower.** No new cell, no ABI change: the new ops are pure SSA in the dispatch bodies; `QE::Un` is one more `Let`.
   The JIT equals the reference machine (`QueuePlan::run`) on the section's probes for every host partition and two rates.
6. **Not done / limits.** `phasor~`'s frequency from the queue (r59_02, r60_02: phasor~ has no queue increment cell; the
   stretch needs a phasor~ arm in lower's queue path, not done); an osc~ phase message (r59_01, r60_01); MIDI coupled to
   the signal graph (r54_01, r55_02: the MIDI branch keeps its refusal); `line~` / `vline~` / signal -> control on the
   queue (sections 30 and 31); a run-time `(int)` of an out-of-range float, `INT_MIN / -1`, `mod k` with 0 < |k| < 1 (C UB / traps in
   hvcc: defined here, no oracle); HV_SIMD_NONE only; ARM link only (newlib's libm and ARM's shift semantics unmeasured).

## 29. Audio input: `adc~` on the host-owned ABI; an input-fed parameter oracle

hvcc's source was quoted verbatim ([P1]-[O3], the quotes checked against the checkout and committed first); hvcc's generated C of
witch-template.pd, template.pd and six shapes `gen/g1..g6`: `hvcc_gen_C.txt` (made by running hvcc). ABI: docs/STATE-ABI.md
"Audio input".

1. **hvcc's lowering.** pd2hv makes `adc~` a heavy `adc` with `channels` (`[1, 2]` without an arg, else `int()` of each
   arg; a control connection into it is an error) [P2]; hv2ir's HLangAdc has no inlet and one `~f>` outlet per channel,
   and reduces each CONNECTED outlet k to a `__inlet` whose buffer is `("input", channels[k] - 1)` [V1]; every adc
   adds all its channels to the graph's input set [V2], numInputBuffers = its max [V4]. ir2c spells the buffer `I<k>`
   [C1] and loads every input buffer at each sample (HV_SIMD_NONE) after the due messages and before the signal
   functions [C2]; `__hv_load_f` copies the bits [C5]. The host passes them non-interleaved (`processInline` [C3]).
2. **pdlang (lower.rs).** `Signal::Adc(key, c)` is a leaf reached only on the ctx ABI (`SendRecvPlan::adc_ok`); every
   reached outlet is loaded once per sample from `in[c * n + i]` and pre-seeded into the per-sample memo (like the
   delayed `r~` and the control-driven sources), so the rest of the graph (binops, the FMA plan, fan-in, dac~) is the
   existing lowering. `pdlang_process_in` + `pdlang_num_inputs` replace `pdlang_process` for such a module. In hvcc
   mode the fan-in order replays HLangAdc.reduce in `InletOrder` (its connections move to their destination list's end,
   outlet by outlet, in object order with the binops [V6]): measured on g5 (adc~ before the `*~`) and g6 (after it).
   In libpd / pdlang mode an `adc~` is a source of Pd's DSP sort like any `~` object, and a fan-in adds in that order
   (docs/DESIGN-delay.md section 12); unit test `lower/delay/fanin_tabsrc_tests.rs` `adc_fanin_adds_in_each_modes_order`
   discriminates the orders on g6 in every mode.
3. **Front end / control.** pdparse.rs and pdtree.rs keep `adc~`'s raw arg tokens (`Node::body`, like `dac~`: hvcc's
   `int()` refuses `2.0`); control.rs drops `adc~` from the static path's host-input refusal list (it has no control
   let) and `check_lowered_classes_opts` admits it on the ctx ABI (an unconnected `adc~` still counts as input).
   `pdlang dev param-info` prints `# inputs N` first for a patch with `adc~` (the drivers' `info` print the same line).
4. **Oracle (param_vectors.py).** ONE input, 2 channels x 4096 samples of exact dyadic values (ramps through 0, a dc, +1,
   -0.0, -1), written ONCE per run to `<scratch>/adc_input.f32`; a row whose patch has `adc~` gets the file's next n
   samples per channel as `in <c> <hex bits>` lines before each `process <n>`; param_hv_main.c (gcc + emcc) and the
   shim decode the same bits into a non-interleaved block (zero for a channel beyond the file's two). A row without
   `adc~` gets no `in` line; param_hv_main.c then passes NULL as before. New row kind `--probe-audio-fail` (an audio
   negative: EXPECTED-FAIL ok iff the spot golden fails on hvcc native AND pdlang native).
6. **Not done / limits.** The render ABI does not lower `adc~` (the sweep / render drivers have no input; R6); `adc~`
   in a sub-patch is flattened but not probed; channels > 2 on OWL are out of bounds in hvcc's own c2owl wrapper (O1);
   p61b (the p61e shape + a `print` on the del) is refused by the static path's text (r61_01;
   hvcc accepts it); HV_SIMD_NONE only; ARM link only.

## 30. hvcc's speed patch test-01-fire.pd: `random` seeded from the build, queue -> `line~`, queue -> `bp~` centre frequency

hvcc's source was quoted verbatim (regenerating, stale 0; the quotes checked against the checkout and committed first: [R1]-[R6]
random, [M1] [M2] the `,` box, [D1]-[D3] delay re-arm + ms -> samples, [L1]-[L5] line~, [B1]-[B7] bp~, [U1] log, [Q1] the
per-sample dispatch); hvcc's own C of test-01-fire's control part + process(), p63b, p63d: `hvcc_gen_C.txt` (made by running hvcc).

1. **(a) `random` seeded from the build ([R2] [R3] [R4]).** hv2ir draws each `random`'s seed at REDUCE time from Python's
   unseeded `random` and bakes it into the C as `cRandom_init(&cRandom_<id>, <int seed>)`; the init order is object order,
   a sub-graph's list at its own position ([R5]) = the FILE record order of the boxes. Every `noise~` adds one more (its own
   `random 8.38861e+06`, [R6]). pdlang: `Patch::random_seeds` from the internal option `--random-seed s1[,s2..]` on the
   `render-emit-*` subcommands (beside `--noise-seed`; no public flag), one per user `random` box in file order
   (`control::random_boxes`: a flattened node by its file position, else its index); `random_seed_map` gives each box
   `state = seed != 0 ? seed : 1` (a C int into a u32). The QUEUE lowers `__random` with its state in a cell held as BITS
   (`QueuePlan::rand_cells`, written by bits at init; `QE::Rand(c)`: `state = (u64 state * 279470273) % 4294967291`,
   stored back, value `(float)(state >> 9) * 0.00000011920929f`; a constant `seed` is `QStmt::SetBits`, a run-time seed is
   refused with QUEUE_VALUE_REFUSAL); the STATIC / timed path folds it at compile time from the same state (`Sim::rand_init`,
   taken from the patch BEFORE the value-object expansion). Without `--random-seed` (or past the end of a shorter list)
   box k's seed is the default `pd_random_init_state(k)`, Pd's own start state for its k-th `random`, through the same
   `cRandom_init`, so an unseeded `random` lowers on both paths exactly as with the explicit default list; a longer list
   is an error naming both counts. RANDOM_SEED_REFUSAL (static) and QUEUE_OBJ_REFUSAL (queue) are left for a `__random`
   with no user box behind it. **Oracle:** `param_vectors.py` reads hvcc's seeds from EACH
   build's `Heavy_heavy.cpp` (`hvcc_seeds`), splits them by box kind in file order (`seed_boxes`: `random [N]` / `noise~`)
   and CHECKS every position against the multiplier in that cRandom's `_sendMessage` (the box's range; noise~ = 8388610):
   a mismatch is a row ERROR, never a silent mis-seed; a random inside an abstraction FILE is not mapped (error). A probe
   whose golden depends on the seeds carries `<stem>.hvseed.txt`: hvcc is then generated with Python's `random` pinned
   (`run_hvcc_pinned`, the harness.py --hvcc-seed shape; 3 builds gave identical seeds). Rows without
   `random` / `noise~` / `.hvseed.txt` get no option and the unpinned build (unchanged).
2. **(b) the `,` box.** Lowered by the queue (`split_msg` local parts, in order, each with the
   incoming `$k`, [M2]); the static path refuses it; item 5 makes such patches REACH the queue.
3. **(c) queue -> `line~` ([L1]-[L5]).** A `line~` with control edges only (`q_line_target`) gets four queue cells n (i32
   bits) x m t, zero at init (sLine_init). `QStmt::LineSet { v, ms: Some }` = HV_SIMD_NONE's ramp: `x = (n > 0) ? x + m :
   t; n = (int)(u32)(fmaxf(0, ms) * sr / 1000.0) (double, run-time sr); m = (v - x) / (float) n; t = v` (note the extra
   `x + m` step when a ramp is interrupted -- probe p63c's discriminator, n63 rejects the Pd-style restart); `ms: None` =
   a jump; `LineStop` = `x = (n > 0) ? x + m : t; n = 0; m = 0; t = x`; any inlet ([L1]: both go to `__line~f`, which
   ignores it); a bang / another symbol is ignored. Per sample, AFTER the due messages ([Q1]): `out = (n < 0) ? t : x; n
   -= 1; x += m` ([L5]), pre-seeded into the memo (`QueueRt::line_words`).
4. **(d) queue -> `bp~` centre frequency ([B1]-[B5]).** A `bp~` with control on inlet 1 only (`q_bp_target`; a q edge on
   inlet 2 keeps the old refusal) gets cells b0 a1 a2 (init = the constant bp~'s loadbang chain values, `bp_coeffs_ir`,
   written by the signal lowering's init) + the stored fc (`[f $1]`, init = the creation fc; a bang re-sends it). An fc
   message runs bp~.pd's chain on the queue in hvcc's f32 ops (`QSim::bp_chain`: `omega = (fc * 6.28319f) / sr`, `c2 =
   cosf(omega) * 2`, `onemr = fminf(omega / max(q, 0.001f), 1)`, `r = onemr * -1 + 1`, `a2 = ((r > 0 ? powf(r, 2) : 0) *
   -1) * -1`, `a1 = (r * c2) * -1`, `b0 = (onemr * 2) * (onemr + r * omega)`; cosf / powf are the libm calls hvcc's C makes)
   and stores the three coefficients; `__hv_biquad_k_f` reads them every sample after the due messages ([B3]:
   HV_SIMD_NONE recomputes nothing else; the filter state is kept).
5. **Reaching the queue.** `c63_queue_entry`: a coupled patch the STATIC path refused, queue-eligible with these
   targets (`q_sig_target` = sig~ / osc~ / line~ / bp~-fc), that has a queue-driven line~ / bp~ or a seeded random, and
   that passes the class check (§16; else an unconnected env~ / tabread / named bng beside it would change the text) --
   ANY queue error returns the static text unchanged. Section 28's runtime-timed entry keeps the earlier targets
   (`coupled_queue_eligible_c62`, its texts unchanged); a host-parameter patch that only the new targets make coupling-ok
   tries the queue and otherwise keeps section 26's text.
8. **Limits.** HV_SIMD_NONE only (SIMD line~ / biquad_k coefficient layouts are not modelled); bp~'s q from the queue,
   `vline~`, other queue -> signal targets (phasor~, ...); a `random` inside an abstraction FILE is not seed-mapped by the
   harness; a run-time `seed` value; a ramp of more than 2^31 samples (C int overflow in hvcc, not modelled); the queue's
   reason for a swallowed refusal is not printed on the c63 route; ARM link only (R15: newlib's cosf / powf unmeasured).

## 31. `env~` (signal -> control) on the run-time queue; `moses` on the queue; hvcc's speed patch test-00-fire.pd

hvcc's source was quoted verbatim (regenerating, stale 0; the quotes checked against the checkout and committed first: [E1]-[E10]
env~.pd / heavy.ir `__env~f` / ir2c SignalEnvelope / HvSignalEnvelope.c HV_SIMD_NONE, [Q1]-[Q5] when the message runs,
[M1]-[M4] moses.pd / `__if`); hvcc's own C of test-00-fire's env~ part + process(), p64a, p64d: `hvcc_gen_C.txt` (made by running hvcc).
Layout: docs/STATE-ABI.md "env~ on the run-time queue".

1. **hvcc.** `env~` = heavy `__env~f windowSize period` (defaults 1024 / 512, ir2c `int()`), one signal inlet, one CONTROL
   outlet. sEnv_init (HV_SIMD_NONE): window <= 1 -> 1; period <= 1 -> 1, > window -> window; hanning `0.5f * (1.0f -
   cosf((float)(2.0 * M_PI * i) / (float)(window - 1)))`, normalised by their float sum. Per sample: `buffer[n] = x * x; n
   += 1`; at `n >= window`: `sum += h[i] * buffer[i]` in index order, `dB = 4.342944819032518f * logf(sum) + 100.0f`,
   clamped at 0 (logf(0) = -inf -> 0), SCHEDULED with timestamp `hv_getCurrentSample() + 1` where getCurrentSample is
   `blockStartTimestamp` -- the START of the process() call, not the frame ([Q1]); then `buffer` shifts by `period` and
   `n -= period`. The message runs before the NEXT frame's signal ([Q2]); a message queued in the render's last frame
   does not run inside the render. `moses` = libs/pd/moses.pd: `[t a a]` -> `[>= k]` (its cold inlet = moses' right
   inlet) -> `__if` k, then the value into `__if` inlet 0 (outlet k ? 1 : 0); hvcc's C fuses the constant-k `>=` into a
   stateless `cBinop_k` (hvcc_gen_C.txt).
2. **pdlang, control (control.rs).** `c64_queue_entry`: a patch with >= 1 `env~`, EVERY env~ a `q_env_source` (signal
   edges into inlet 0 only, >= 1 outgoing edge), every other coupling a section 30 queue target (`param_coupling_c64`),
   not MIDI-decoupled, no mixed binop inlet. It is tried BEFORE the static path (no such patch had a plan before: the
   static path refused its env~, or engaged nothing and the class check refused it); if the queue (or the class check
   with env~ admitted) refuses, the flow below runs unchanged, and where the static path names env~ the queue's cause is
   appended (`; the run-time control queue refuses it: ...`). `build_queue` makes one target per env~ (`QTarget::env`,
   shape [F], one payload float = the dB; body = the env~ outlet's propagation, [Q4]) in hvcc's signal order
   (`snapshot_signal_order`: leaves in node order, parents first, [Q5]), `QueuePlan::envs` (`QEnv` node / window /
   period / target / block, `env_args` = [E1] [E3] [E5]; a window above 16384 or a non-number is refused; `block` is
   64, or in libpd / pdlang mode the `N` of a `block~ N` canvas below one tick, docs/DESIGN-block-unit.md "`env~` below
   one tick"), capacity + 1 per env~.
   `moses` needed nothing new: the value-object expansion of moses.pd and the queue's `__if` (section 14) lower it on
   the queue (probe p64d; test-00-fire's two moses per crackles).
3. **pdlang, signal (lower.rs).** The env~ input is resolved like a snapshot~'s (`sc_input`, after every earlier tree, so
   no other slot order moves) into `SampleGraph::sig_env`. `pdlang_env_init<k>` (called by init) computes the hanning
   weights at run time with the target libm's `cosf` (nobuiltin); `pdlang_env<k>(block, x, ts)` runs after the sample's
   signal: fmul / fadd without contraction, `logf` nobuiltin (the libm hvcc's C calls; no libm bar needed), the
   select clamp, then a queue node exactly as `pdlang_q_push` queues one (first free node, next insertion number,
   `q_min` lowered), then the forward shift loop. `ts` is the frame loop's start `now + 1`, read once before the loop.
   The class check admits env~ only in a module that holds `pdlang_env_init0`.
6. **Limits.** HV_SIMD_NONE only (the SSE / AVX sums and their 4 / 8-sample stamps are not modelled); an env~ fed by a
   signal fan-in is refused (sc_input, section 21); hvcc's `hv_memcpy` shift overlaps (C UB) when period < window / 2: pdlang
   copies forward (not probed against hvcc); several env~ in nested sub-patches use pdlang's flattened leaf order (the
   fire patches' env~ chains are independent, so their order is unobservable there); a host-parameter or MIDI patch with
   an env~ keeps its section 26 / 22 refusal; window <= 16384; the render ABI (`render-emit-mul*`) EMITS env~ patches (p64a: rc 0 on all six emit subcommands) but
   no render-ABI run of one is measured (no sweep row); ARM link only (newlib's cosf / logf unmeasured).

## 32. FascinationMachine patches: the host-parameter refusal names its cause; fed `tgl`, `phasor~` frequency and `snapshot~` on the run-time queue

1. **Unmask (no behaviour change).** `PARAM_SIGNAL_REFUSAL` is kept verbatim as the prefix and gains
   `; the run-time control queue refuses it: <cause>`: on the coupling-check site the first coupling edge the check
   rejects (`param_coupling_failures`: "a signal -> control edge: ..." or "a control edge into a signal object the queue
   does not drive: ...", with both nodes, the outlet and the inlet), on the c62 site the class check's / `build_queue`'s
   own error. `pdlang dev queue-diag <f> --all` (dev-only, `control::queue_census`) lists EVERY failing coupling and every
   class-check / queue refusal (each refusal's node removed before the next run: a census approximation, never used to
   compile).
2. **Rule A: a fed, unnamed `tgl` on the queue.** `expand_queue` expands it into libs/pd `tgl.pd` (`inlet -> [f 1] ->
   outlet`, `[f 1] -> [== 0] -> [f 1]` cold inlet) with the same `expansion` template the static path already used. An unfed or named tgl keeps `QUEUE_HOST_REFUSAL`.
3. **Rule B: `phasor~` frequency.** `q_phasor_target`: a `phasor~` whose every incoming edge is a CONTROL edge into inlet 0
   (none into the phase inlet) is a queue signal target (HLangPhasor -> `__phasor_k~f`). Its cell is the osc~ frequency
   cell of section 27 (`QStmt::SetInc` = sPhasor_k_updateFrequency with the run-time sr; a bang / symbol ignored); its
   initial increment is the creation arg's (default 0). `QueuePlan::phasor_nodes` marks it; lower reads the cell after
   the sample's due messages and runs `__hv_phasor_k_f` (`phasor_sample`, no cosine stage).
4. **Rule C: `snapshot~`.** `q_snap_node`: every edge into inlet 0, at least one from a signal object and one from a
   control object. Only the HOST-PARAMETER route accepts it (`param_coupling_ok_c67`; every other route keeps its own
   check). State: one armed f32 cell (0 = `__HV_SAMPLE_NULL`), appended after every earlier cell; ANY message into it is
   `Store(cell, 1.0)` (sSample_onMessage). One queue target per snapshot~ (`QueuePlan::snaps`, `snapshot_signal_order`)
   whose float leaves its outlet. Per sample, after the sample's signal, each `pdlang_qsnap<k>(base, x, now + 1)` (x =
   the snapshot~'s input this sample) queues the float when armed, with the next insertion seq (equal-ts FIFO), and
   disarms; one queue node per snapshot~ is reserved in the capacity. Refused, named: a patch with both a queue
   snapshot~ and an `env~` in hvcc mode (`QUEUE_SNAP_ENV_REFUSAL`; libpd / pdlang mode builds it, section 87), and >= 2
   queue snapshot~s in an S5-nested patch whose plan order
   `HvGraphs::before` does not prove (lower).

## 33. FascinationMachine patches: a run-time `lop~` / `hip~` cutoff, a constant `osc~` phase and an unfed unnamed `tgl` on the run-time queue

All three rules are on the run-time queue only; every static / timed path is unchanged. In libpd / pdlang mode a
`lop~` / `hip~` cutoff from sources of numbers, loadbang-time or run-time, goes through the `sig~` or carrier of section
106 instead of Rule D's cells.

1. **Rule D: a run-time `lop~` / `hip~` cutoff.** `q_lop_target`: a `lop~` / `hip~` with >= 1 edge into the cutoff inlet 1,
   every one from a control object, every inlet-0 edge from a signal object, nothing into another inlet. It joins
   `q_sig_target` (the host-parameter coupling check accepts the control edge); it is NOT in `c63_queue_entry`'s trigger
   list, so a non-parameter patch whose only queue target is a lop~ keeps its static text. State: three cells
   `[gain, b, fc]` (`QueuePlan::lop_cells`); fc = the creation arg (lop~ 22050, hip~ 0); gain / b are written at init by
   lower from the SAME init IR a constant lop~ / hip~ uses (byte-identical arithmetic). A cutoff message is
   libs/pd's `[f $1]` (a float stores fc, a bang reuses it, a symbol is `QUEUE_VALUE_REFUSAL`) then, in f32 queue ops
   (`QSim::lop_chain`, cBinop semantics):
   - lop~ [L1]: `w = 6.28319 / sr; k = max(min(fc * w, 1), 0); b = k - 1` (b stored first: `[t a a]` outlet 1);
   - hip~ [L2]: `w = (max(fc, 1) * 6.28319) / sr; c = max(min(1 - w, 1), 0); g = (c + 1) * 0.5; b = c * -1` (g first).
   Each sample, after its due messages [Q1], lower loads gain / b into the per-sample cache (`lop_coef_key(slot, j)`,
   key region `usize::MAX / 256`); `Signal::RPole` reads b (and lop~'s k) and `Signal::HipGain` reads g from it -- the
   `__var~f` values hvcc's `__hv_rpole_f` / `__hv_mul_f` read every sample [V1] [R2]. The lop~ / hip~ arms accept the
   inlet-1 edge only for such a node.
2. **Rule E: a phase into `osc~`.** Targets: `q_osc_phase_target` (a SIGNAL frequency -- every inlet-0 edge from
   a signal object -- and >= 1 control edge into inlet 1: `__phasor~f`, sPhasor_onMessage [O4]) and the section 27 k-rate
   osc~ with a phase edge (`__phasor_k~f`, sPhasor_k_onMessage [O5]). Two cells `[bits, flag]` per such osc~
   (`QueuePlan::phase_cells`). A float CONSTANT p: `bits = phasor_phase_bits(p)` (the static fold of hvcc's f32 wrap loops,
   then `(u32)(p * 2^32)` in double) as `SetBits` + `Store(flag, 1)`; a RUN-TIME value: `HvPhase { cell, f }` +
   `Store(flag, 1)`, the same conversion at run time with no loop (for |p| < 2^24 the loops end at one f32 rounding of the
   exact wrap, `p - floor(p)` for p < 0, `(p - ceil(p)) + 1` for p > 1). Where hvcc's C is undefined -- a wrap that ends at
   exactly 1.0, a NaN, an infinity, |p| >= 2^24 (hvcc's loops may never end) -- the phase is 0, as hvcc's native build
   converts the cases it renders (docs/HVCC-SCOPE.md, "Phase messages"; `tests/cases/hvphase.mk`). A bang / symbol is
   ignored. Each sample, right after its due messages and
   BEFORE the k-rate oscillator kernels, a set flag copies the bits into the oscillator's phase and clears ([O6]: the
   sample's output is the current phase). The increment is untouched. This is hvcc mode's rule; the pd modes store any
   float and apply Pd's phase (section 89).
3. **Rule F: an unfed unnamed `tgl`.** `expand_queue` expands an unnamed `tgl` into libs/pd tgl.pd whether fed or not (an
   earlier rule required a feeder). tgl.pd has no loadbang, so an unfed one never outputs -- hvcc's graph exactly. Found by the
   census: chronos.pd's tgl is fed only by chronos's `inlet`, which FascinationMachine I and II leave unconnected. A named
   tgl keeps `QUEUE_HOST_REFUSAL`.

## 34. FascinationMachine patches: `vcf~` (static + a run-time q on the queue), `vd~` extra args; the `pipe` bound and the queue-size limit measured


1. **`vcf~` = libs/pd/vcf~.pd ([V1]).** Inlets by x: 0 = `inlet~ in`, 1 = `inlet~ f` (the centre frequency, a SIGNAL),
   2 = `inlet q` (control); outlet 0 = real, outlet 1 = imaginary. lower's `vcf~` arm builds hvcc's signal graph op
   for op from existing kernels, memoised per node (`vcf_inner_key`): `w = f * kw` (`kw = 6.28319f / sr`, the loadbang
   `/`, init-time, persisted in the filter's `k` slot); `cf = fmaxf(w, 1e-05f)`; `m = fminf(cf, qv)`; `omr = m *
   invq`; `negr = omr - 1`; `re = (x * omr) * amp`; `c = cosf(cf)` (the `@hv_obj __cos~f`: libm, nobuiltin --
   NOT the cos~ polynomial; the sub-canvas body is not used by hvcc); `s = sqrt~(1 - c * c)` (the masked root,
   `Signal::SqrtPos`); then `__cpole~f(re, ZERO, negr * c, negr * s)` as `Signal::CFilt` with the new
   `FilterKind::Vcf` = the cpole recurrence WITHOUT the user cpole~'s `*~ -1` ([V2]: vcf~.pd feeds `__cpole~f`
   directly; probe n69 proves the difference). No fma applies inside the abstraction ([V12]: `*~ (14)` has two
   outlet connections, `*~ (24)` feeds `-~ (25)`'s right inlet), and the composite's synthetic keys never meet the
   FmaPlan. Inlets 0 and 1 must be connected (an unconnected one is an unverified hvcc reduction, refused by name);
   a q edge is accepted only when the queue drives it.
2. **The q chain** ([V1] [V9] [V10]): `[f $1]` -> `[moses 1e-05]`: q >= 1e-05f -> (min~ right, invq, ampcorrect) =
   (q, 1/q, 2 - 2/(q + 2)); else (incl. NaN) -> (-1, -1, 1). `control::vcf_q_values` folds it in cBinop f32 (the
   creation q, default 0: `FilterInstance::vc`, compile-time constants). On the queue (`q_vcf_target`: control edges
   into inlet 2, signal edges into 0 / 1; joins `q_sig_target`): four cells [qv, invq, amp, q] initialised to the
   folded creation values (no init IR); a float stores q (a bang reuses it, a symbol is QUEUE_VALUE_REFUSAL); a
   constant q stores the folded values, a run-time q emits `If(q >= 1e-05f)` over the two store sets. lower loads the
   three cells into the per-sample cache (`vcf_coef_key`, `QueueRt::vcf_words`) right after the sample's due messages
   ([Q1], the `__var~f` values [V11]); `Signal::VcfCoef` reads the cache, else the constants. STATE-ABI unchanged (two
   zeroed state words per vcf~ = cpole~'s, queue cells only for a queue-driven q; no existing offset moves).
3. **`vd~` / `delread4~` extra args.** hvcc's vd~.pd / delread4~.pd declare and read only `$1` ([VD1] [VD2]), so an arg
   after the table name is ignored (FascinationMachine's pingpong2vd~.pd: `vd~ $0-ping 100`); found by `ci/run.sh fm`
   once vcf~ let III reach the signal walk. Probe p69d: `vd~ dl 100` equals `vd~ dl` bit for bit.
5. **The `pipe` 8-slot bound (FascinationMachine II) -- not proved; reason measured (`pipe_note.txt`).** hvcc's
   reference build has no `-DNDEBUG` ([A2]), so a 9th message on one `__delay` aborts hvcc ([D2] [A1]): no defined
   drop to model. II's two pipes are swinger4.pd's `pipe $1` fed by the metro chain; the count proof sees 32 `Sched`
   on one path of the metro body (path-insensitive over FascinationMachine's complementary spigot pairs: 2 per level
   over 5 levels) and the pipe's ms is written at run time by the `Tempo` host bodies (section 16's timing bound needs
   a constant delay). A sound bound exists in principle (the pipe delay t/8 and the metro period t come from the same
   host value at every tick, so successive windows are disjoint) but needs a path-sensitive pending walk with a
   proven complementary-pair invariant and a relational timing bound; not built. QUEUE_SLOTS_REFUSAL unchanged.
6. **The queue-size limit (FascinationMachine I) -- measured, kept (`qsize_note.txt`).** `MAX_QUEUE_STMTS` (50 000)
   trips; the program is finite: 55 643 statements, 22 targets (a pure size bound, not a loop; II 33 277, III 5 577).
   With the bound raised AND the two-snapshot~ guard bypassed (temporary instrumentation, measurement only), the native
   emit takes 135.7 s for a 24.8 MB object, ARM 175.6 s / 16.6 MB, wasm > 900 s: not a reasonable compile, so the bound
   is not lifted. The size is the fully unrolled dispatch bodies (every path through the spigot / sel trees as
   straight-line IR); sharing sub-bodies is a code-generation task.
8. **Limits.** A q message on the static (loadbang-only) path into vcf~ is refused (no static q chain); an
   unconnected vcf~ signal inlet; HV_SIMD_NONE only; ARM link only for the new rows (R15: newlib's cosf unmeasured).

## 35. FascinationMachine patches: nested run-time-queue `snapshot~`s in hvcc's per-graph order, a signal-fed `phasor~` on the queue, a `vcf~` q on any control route

FascinationMachine III compiles for all three targets and MATCHES hvcc.

1. **Rule G: the order of several queue `snapshot~`s in a nested patch.** hvcc orders each GRAPH on its own [O1]: its
   leaves in object-dict order, each preceded depth-first by its unordered parents over ALL inlet connections [O2]; a
   sub-patch / abstraction is ONE object of its parent and runs contiguously there [O4] [O7]. A control `outlet` is a
   `__outlet` IR object kept at its ordinal [O6] [O8]; its message goes to the graph's outlet connections, so inside its
   graph it is a LEAF whether or not the parent connects it [O9] [O10]. Two snapshot~s armed for one sample queue their
   floats at the same timestamp, FIFO [S2] [S4]: their `__hv_sample_f` order is their delivery order.
   - Built: `Patch::hv_outlets` (each control outlet of a flattened sub-canvas -> its in-canvas sources; the splice drops
     the node) and `Patch::hv_tree` (the canvas tree of EITHER flattening; the historical path fills both only
     for a Compat::Hvcc file with a signal -> control object, so every other patch stays equal to `parse_patch`).
     `HvGraphs::snap()` reads `hv_tree`, models the outlets as kept leaves and so never needs a "spliced
     outlet" refusal; `HvGraphs::delay()` is the per-graph delay model byte for byte (`canvases`, texts in `HV_WHAT_DELAY`).
     `hv_snap_order` orders every pair by `before`, Kahn with plan-index ties; lower calls each `pdlang_qsnap<k>` in
     that order (cells, slot interning and the queue plan unchanged). A pair the model does not prove is refused with its
     cause appended ("... cannot prove: <cause> (hvcc accepts it)").
   - III: chronos.pd's three outlets 1-3 are unconnected in III (the old guard's Err came from treating their `/ 2` as
     leaves); with the outlets modelled the order is chronos osc~ snapshot~, chronos phasor~ snapshot~, random_source's
     -- exactly hvcc's generated C for III.
2. **Rule H: a signal-fed `phasor~` on the queue** ([H1]-[H4]). With Rule G, III stopped at random_source.pd's `sig~` ->
   `phasor~` (the signal walk). hvcc picks `__phasor~f` by the connection format alone; `queue_plan_with_signal_cells`
   now sets `ControlPlan::phasors` = every phasor~ with >= 1 inlet-0 edge, all from signal objects, nothing into inlet 1
   (`PhasorMode::Signal`, the kernel the static path lowers). One rule.
3. **The seed map for an abstraction's `noise~` / `random`** ([R1]; harness only). III's `noise~` lives in
   random_source.pd; `param_vectors.seed_boxes` read the root file only. `seed_boxes_deep` walks user abstractions; an
   abstraction box is mapped only when its (kind, range) class has one box in the tree (the multiplier check cannot tell
   two apart), else section 30's root-only list. hvcc's build and run are unchanged.
4. **Rule I: a `vcf~` q on any control route** ([C1]-[C7]; judge j69b). vcf~ inlet 2 is `inlet q`, an ordinary control
   connection into the q chain; nothing depends on the sender. `c63_queue_entry` += any `q_vcf_target` (the section 34
   shape), so a delay's msg (j69b) or a loadbang msg (p70f) drives q on the queue. The static path's text for vcf~ inlet
   2 is `VCF_Q_STATIC_REFUSAL` (a control inlet, lowered only on the queue), never "signal-only object"; when no
   queue path takes the patch, "; the run-time control queue does not take this patch: <first unlowered coupling | MIDI
   | mixed inlet>" is appended, and a vcf-only queue entry that the class check / queue refuses appends that cause
   (corpus-errors `r70_01`). This is hvcc mode's rule; libpd / pdlang mode keep a `vcf~`'s q in a carrier the static
   schedule sets from a loadbang-time float and the queue from a run-time one, and use these q cells and this text
   only for a creation q below 0 or above `BIGFLOAT` or a q source that may send a word (section 106).
6. **Limits.** I: the queue-size bound and, behind it, the same snapshot~ shapes (not re-measured with the bound
   lifted); II: the `pipe` 8-slot bound, and its abstraction noise~ seeds are not mapped (two noise~ of one class);
   IV: `tonic`'s arrays; V: `s~` in a signal sub-patch. The census (this section's refusal census, kept outside this repository) is unchanged from the base: it sees
   queue refusals only. A snapshot~ pair tied on one leaf is still refused (DFS connection order not modelled).

## 36. `[symbol stop(` into `delay`, FascinationMachine III gated + benchmarked, `s~` / `r~` inside a signal sub-patch

Quotes `crates/pdlang-codegen/testdata/fm7/hvcc_quotes.txt` (the quotes checked against the checkout: stale 0).

1. **`[symbol stop(` into `delay`.** hvcc's generated `__switchcase` ([W1], ControlSwitchcase.get_C_impl) sets
   `msgIndex = 1` when element 0 hashes to `symbol` and switches on `msg_getHash(m, msgIndex)`; the chosen outlet gets
   the ORIGINAL message. A lone `symbol` reads past the end: `hv_assert` in msg_getHash ([W2]); hvcc's reference build
   aborts (measured). delay.pd ([W5]) routes inlet 0 through `__switchcase stop`. The
   queue path expands delay.pd verbatim (its generic `switchcase` already had the rule); the STATIC schedule and the
   TIMED table hand-write `del` / `delay` and tested element 0 only, so `[symbol stop(` took the default (clear +
   reschedule): an extra bang (del18, p71a). Fix: `control::switchcase_key` (hvcc's msgIndex rule) + `del_is_stop`,
   used by both hand-written paths; a lone `symbol` is refused (`DEL_LONE_SYMBOL_REFUSAL`; corpus-errors `e71a`, where
   the static schedule's symbol text is the one reported). The default path is unchanged (the time is set only by a
   float element 0, [W6]). All of this is hvcc mode's only: in libpd and pdlang mode `del`, `sel`, `route` and `swap`
   follow Pd (src/x_time.c, src/x_connective.c at f009fd8d), where a float is a float whatever its bits, and `del` /
   `swap`, with no symbol method, answer any `symbol` message (`symbol stop` included) with Pd's
   `<class>: no method for 'symbol'` post and nothing else (`prims::pd_no_symbol_class`; `tests/cases/symhash.mk`).
2. **Switchcase audit** ([A1]: every libs/pd file naming `__switchcase`, with the connections into it computed from
   the text). metro / pipe / line / timer on the queue expand the abstraction (generic rule): `p71c` (`symbol stop`
   into a running metro) PASS before and after the change. sel / select / route / swap / random are value-object templates
   through the generic static switchcase (rule present): `p71e` (sel, `symbol foo` / `symbol baz`) PASS; `p71d` (route
   with a symbol) is REFUSED by the static schedule's symbol rule (no wrong output). pipe / line / spigot have no
   switchcase in hvcc (pipe's flush / clear compare element 0 only, as pdlang). threshold~'s switchcase IS fed by its
   left `inlet~ -~>` (`set` -> slice -> `__schmitt~f` inlet 1); pdlang makes every left-inlet message a no-op
   (p53c measured = hvcc), the same with or without the symbol skip. delwrite~ / tab*~ control messages are not
   lowered. Of the 18 delay forms del18 and the other 15 control rows PASS; del14 /
   del15 are refused.
3. **FascinationMachine gated.** `ci/run.sh full` ends with `fm_gate_run`, which runs `tests/tools/fm_report.py --top P
   --gate P --events-dir E` for each patch P of `FM_GATE_PATCHES` with its events folder E from `FM_GATE_ROWS`
   (`ci/run.sh`) and exits 1 unless every line is `PARITY MATCH`.
5. **`s~` / `r~` inside a signal sub-patch** ([R1]-[R13]). Measured first: hvcc's own C for V reads the birds
   `$0-modall` var (`__hv_varread_f`, process loop line 3337) BEFORE writing it (line 3562): the previous sample,
   where the flat rule says the current one. Model: remap_send_receive (root, all names, BEFORE reduce) removes s~ /
   r~ and add_object's `__var~f` + `__varwrite~f` (the s~'s input) and a `__varread~f` (the r~'s outlet) at the END
   of the s~ / r~'s OWN graph's dict, after every kept object (graphs, IR objects incl. `inlet~` / `outlet~`) and
   before every object reduce replaces (dac~ / adc~ / HLang binops). Leaves in dict order with depth-first parents;
   the varread is a root, placed by the first leaf that reaches it. So: read first (Delayed) iff the write's own chain
   or a KEPT leaf of the graph reaches it; write first (Alias) iff only REPLACED leaves do. Built:
   `control::SIGSUB_SENDRECV_CLASSES` pass the signal sub-patch guard; `lower::SendRecvPlan::sub_graph_reads` +
   `HvGraphs::var_read_first` resolve each r~ for the proved shapes: every send / receive of the patch in sub-canvases,
   one canvas per name, one connected s~ per name, one sending name per canvas, and (with delay lines in the patch) no
   delay-line object in an s~ input chain; DelayPlan's guard exempts these classes only then. Everything else
   is refused with its cause (unit tests `lower::fm7_tests::sub_graph_refusals`; corpus-errors `e71b`).
   Probes (goldens = hvcc native + emcc before any pdlang run): p71f (outlet~ leaf:
   Delayed), p71g (a dac~ inside the sub: Alias), p71h (two `$0` instances, V's birds shape) PASS aN / aW inf; n71b
   (the flat rule's golden) rejected. V's birds: `var_read_first` = read first, = hvcc's C
   (unit test `fm_v_birds_read_first`).
8. **Limits.** A name used in two graphs, an s~ / r~ at the root beside one in a sub-patch, two connected s~ of one
   name in a sub-patch, two sending names in one canvas, a delay-line object in an s~ input chain, a sub-patch r~
   reaching a leaf of unmodelled class or an outlet message: refused (hvcc accepts them). `throw~` / `catch~` and the
   table classes inside a sub-patch keep their refusal. route with a symbol message stays refused (static
   symbol rule).

## 37. FascinationMachine patches: a signal into `delread~`'s inlet 0 is dropped (V matches hvcc), `@hv __random` on the queue measured; `t s` and a symbol into `pack`'s left inlet

Quotes: this section's hvcc source quotes, kept outside this repository (the quotes checked against the checkout: 21 blocks, stale 0, committed before the
first code commit). The step's probes and their goldens were written before any run; first hvcc native + emcc
alone rendered the goldens, then pdlang ran on them.

1. **What hvcc does with an edge into `delread~` inlet 0** ([D1]-[D9]). libs/pd/delread~.pd's inlet 0 is `inlet
   delay-ms`, a CONTROL `inlet`: a float sets `* $2`'s operand and re-runs `t a a a` -> `__tabhead` / samplerate /
   `max HV_N_SIMD` / `-` -> `t b a a` -> `__delay` + the `__tabread~f` seek + `clear` (the table read is re-seeked by
   messages only). A connection takes its SOURCE outlet's type ([D2]-[D5]; line~.pd's `outlet~ ~f>`), so FascinationMachine
   V's pingpong5~ (`hsl` -> `[$1 5(` -> `line~` -> `delread~ $0-ping 100` / `$0-pong 100`) gives the inlet a SIGNAL
   connection; the `__inlet` forwards control connections only ([D6]) and no object makes a message from a signal
   connection ([D7]). Measured on hvcc's generated C for that shape (`t1`, scratch): `__hv_line_f(&sLine_..., Bf1)`
   then `__hv_tabread_f(&sTabread_..., Bf1)` overwrites the buffer, and no control function reads the line~: the delay
   stays at its creation argument. Vanilla Pd refuses a signal -> control connection at load (the edge is dropped), so
   both agree. `vd~` / `delread4~` have a SIGNAL inlet 0 (`inlet~`, [D8] [D9]): their delay time is their normal
   signal input, not this rule.
2. **Built.** `lower::DelayPlan::build` skips an edge into `delread~` inlet 0 whose source is an object of a class
   pdlang lowers with signal outlets only (`control::is_signal_only_outlet_class`: a `LOWERED_SIGNAL` class other than
   the sinks and `snapshot~` / `threshold~` / `env~`), `lower::delread_dropped_signal_edge`. The read is then the
   fixed read at the creation argument, and the source is not pulled (no output depends on it; hvcc computes
   it into a dead buffer). A CONTROL message (the [D1] re-seek path), and so a signal -> control object's outlet, is
   lowered on the run-time queue (item 8); a sub-patch `outlet~` into `delread~` keeps its refusal. Probes: p72a (`line~` -> `delread~`), p72b (V's fan-out:
   ONE line~ ramping 0 -> 50 ms over 960 samples -- a new value every sample, inside every block -- into two delread~
   of two tables: no delay ever changes, per block or per sample), p72c (p72a inside a signal sub-patch, the
   per-graph delay order) PASS aN / aW inf, aG MATCH; n72b (a golden that applies the line~ as the delay) EXPECTED-FAIL
   ok. Retired corpus-errors row `herr32_e_edge` (`osc~` -> `delread~` inlet 0): MATCH
   inf native + wasm.
3. **`@hv __random` on the run-time queue** ([R1]-[R4]): lowered (section 30: `QE::Rand` on a cell
   holding the state as bits) WHEN the build's seed for the box is supplied; hvcc draws the seed at compile time with
   Python's unseeded `random` ([R2]), so pdlang takes hvcc's own (`param_vectors.hvcc_seeds`, which maps the one
   `random 40` inside birds.pd). Measured: V without seeds -> rc 15 `@hv __random ... is not
   lowered by the run-time control queue`; with hvcc's seeds
   (`--noise-seed 1961586819 --random-seed 988782993` for that build) -> rc 0. No code change was needed.
5. **BF-10: `t s`** ([C1]-[C4]): HLangSequence turns each `s` / `symbol` cast into a `__cast_s`; HV_CAST_SYMBOL sends
   element 0 a bang -> the SYMBOL `bang`, a float -> the SYMBOL `float`, a symbol -> the message as is, a hash ->
   nothing. Built on the static schedule (`control::Cast::S`, `cast_s`): only for a trigger whose every edge (at least
   one) goes straight to a `print` inlet 0 (`trigger_s_to_print`), so the symbol messages reach nothing but the print
   hook, as print-only symbol atoms (hvcc mode; the pd modes' casts are Pd's, `l` included: section 11, "Symbols at load").
   Anything else keeps `trigger cast `s` is not supported (only a, b, f)` (rows
   herr35_h18 -- outlet 3 into a `del` -- and new `e72b`); the run-time queue keeps it too. Forms: f71_tr06 / tr07 /
   tr08 / tr16 MATCH native + wasm vs golden and hvcc NONE + emcc; probes p72d (bang /
   float / `symbol dog` / `foo bar` / `stop`), p72e (`t b s f a` on `symbol stop` and on 5) PASS; n72a (`s` as `a`)
   rejected.
6. **BF-11: a symbol into `pack`'s left inlet** ([P1]-[P4]): cPack_onMessage inlet 0 stores a SYMBOL (or HASH) element
   as a HASH (`msg_setHash(msg_getHash)`, hv_string_to_hash), which msg_toString prints `0x%X`. Built on the static
   schedule: when every successor of the `__pack` is print-only (`Sim::successors_print_only`), the element is stored as
   the text `0x<hash>` (the only thing that can reach it is a print hook, which prints exactly that); a section 20 hash
   atom and every other route keep the refusal (`e72c`: `f` refuses the stored hash first). The run-time queue keeps
   QUEUE_VALUE_REFUSAL. f71_pk16 MATCH; probe p72f (`foo 5`, `7`, `symbol bar` into `pack 0 0 0`: `0x8FEA6375 5 0`,
   `7 5 0`, `0x6D60E6E 0x27F6E557 0`) PASS.
8. **Limits.** A CONTROL delay time into `delread~` (the [D1] `__tabhead` / `__delay` re-seek on the message path) is
   lowered on the run-time queue from every route: `control::q_delread_target` gives the reader two queue cells (the
   ms, the creation argument until a float first atom stores another; a pending flag every message sets), and at the
   message's own sample, before its signal, `lower/delay.rs` `hv_delread_apply` re-seeks the read head from the table's
   head as libs/pd/delread~.pd does (the rule and the delay past the line: docs/HVCC-SCOPE.md, "Delay time
   messages"; rows `tests/cases/hvdelt.mk`, among them e72a as `hvdt_e72a_ctl_float_into_delread`, and the library
   patch Pluck). `t s` into anything but a print, a symbol into `pack`'s
   left inlet whose pack output reaches a non-print object, and both on the run-time queue: refused. The static
   schedule's timed table (the same `Sim` code, a `del` dispatch) takes the same two rules: probe p72g (`t s` and a
   `pack` symbol from a `del 10` dispatch) PASS; `pipe` / `timer` dispatches are not
   probed.

## 38. FascinationMachine patches: IV's root `#X array` graphs and a read-only `tabread` on the run-time queue

Quotes: this section's hvcc source quotes, kept outside this repository (the quotes checked against the checkout: 30 blocks, stale 0; base quotes committed
before any implementation or exploratory run; ADDENDUM S1-S4 + F6 after the `ci/run.sh fm` runs on the rule A build
(item 1) and on the first `tabread` rule's build showed quantizer2's `set`, before the first implementation commit;
ADDENDUM 2 (C5) with the probes). This section's probes and their goldens were written before any run; first hvcc native + emcc alone rendered the
goldens, then pdlang ran on them.

1. **Step 1 (rule A, DESIGN-parser §2.17).** IV's two root `graph` sub-canvases (`minor_scale` / `major_scale`, 128 floats
   each, flags 1) are accepted by the S6 `pd` flattening; their tables reach `Patch::arrays` as on the flat path. IV's
   next blocker, measured: `tabread` (inside quantizer2) `is not lowered by the run-time control
   queue`.
2. **What hvcc does with `tabread` at run time** ([C1]-[C5] [S1]-[S4]). libs/pd/tabread.pd: a float x -> `t f b`: the bang
   first -> `symbol $1` -> `table $1 length` -> system = `(float) hTable_getLength` -> `- 1` -> `min`'s right; then x ->
   `max 0` -> `min` -> `__tabread`: cTabread inlet 0 outputs `buffer[(hv_uint32_t) x]` iff x >= 0 and x < size (on the
   message's own timestamp); a bang makes nothing (`__cast_f`, [C5]); inlet 1 (`route set`) re-targets the table by
   hash (`hv_table_get` -> the public tables' switch [S2]-[S4]): `set NAME` of the tabread's OWN table returns the same
   HvTable (a no-op). FascinationMachine's quantizer2 sends exactly that at its loadbang (`loadbang` -> bng 5 ->
   `[set minor_scale(`, [F6]); the `ci/run.sh fm` run on the first `tabread` rule's build
   measured it (that rule refused the `set`).
3. **Built (rule B).** `control::expand_queue` splices libs/pd/tabread.pd (section 18's template, `__tablen` standing
   for the length chain) for a `tabread` whose creation-arg table is declared and non-empty in a patch with NO `tabwrite`
   (`queue_tabread`): the table is READ-ONLY on the queue. `QSim::send_inner`: `__tablen` emits the constant length;
   `__tabread` inlet 0 on a run-time float emits `QStmt::If(QCond::TabIn(f, len), [Let(l, QE::TabRead(t, f)), emit l])`
   (a compile-time float folds exactly); inlet 1 `set` of its own table = no-op, a float / bang = ignored, another table
   = `QUEUE_TABSET_REFUSAL` (in `QUEUE_NEW`, so the queue reason is reported). `QueuePlan::tables` holds each read table's
   exact binary32 contents (empty on every earlier plan). IR (`lower::QGen`): a private constant `[len x float]` global
   `pdlang_qtab<t>`; `TabIn` = `fcmp oge f, 0` and `fcmp olt f, (float) len` (NaN false; equal to cTabread's integer test
   for every f below 2^32, the cast's defined range), `TabRead` = `fptoui` + in-bounds GEP + load. Not state: STATE-ABI
   unchanged. The reference machine (`QMachine::walk`) mirrors both.
5. **Probes.** p73a (static loadbang read with the clamps), p73b (`--probe-it 2`: metro 10 -> counter -> `tabread tb`
   on the run-time queue, [7 8 9 0] from d 2 + n 3, plus the loadbang's `set tb` no-op), p73c (two arrays in one graph,
   save flags 0, finalized sizes 8 and 1) PASS 7/7 + ARM; p73e (audio: the same counter into a SIGNAL abstraction
   `tabread` -> `sig~` -> `outlet~` -> dac~) PASS aN / aW inf, aG MATCH; n73a (a golden without tabread.pd's clamp)
   EXPECTED-FAIL ok. Retired corpus-errors row r50_07_tabread_in_queue (a metro's BANG into tabread prints nothing,
   [C5]): sweep native inf / wasm-vs-emcc inf; its print trace is empty on hvcc native + emcc and pdlang alike.
   New refusal rows: e73a (DESIGN-parser §2.17), e73b (`set ti` of another table into a queue `tabread th`; hvcc
   compiles it and prints 1 4 4 4 4). Unit tests `control::queue_tabread_tests` (3).
6. **Limits.** `tabread` on the queue in a patch with a `tabwrite` (a mutable table) keeps QUEUE_OBJ_REFUSAL; a run-time
   `set` of another table is refused; `tabread~` / `tabosc4~` etc. are not touched. p73d (p73e's shape with `sig~` and
   `dac~` in the ROOT canvas and a control-only abstraction) is refused by the older historical flattening rule, measured
   identically on the base binary (fragment); not this section's rule.

## 39. Shared run-time queue dispatch bodies: FascinationMachine I fits

Code:
`control::QSim::send` (memo mode), `share_plan`, `QStmt::Call`, `QProc`, `QTarget::sbody`, `QMachine`;
`lower::build_queue_fns` / `QGen`.

1. **The problem, measured** (baseline on the tree before the change, with a scratch-only instrumentation). Section
   14's dispatch bodies are fully unrolled: every path of a message is emitted again. FascinationMachine I: 74 194 send
   calls reach only 861 distinct EXACT keys (node, inlet, the atoms with their constant bits), i.e. 98.8 % regenerate a
   subtree already generated with the same message; the repetition is a power-of-two fan-out (spigot `__if` levels
   reached 64 .. 2048 times), so the flat program is 55 643 statements (bound 50 000; with the bound raised the native
   emit took 134.9 s / 24.8 MB, arm 180.8 s, wasm > 900 s). III 5 577 / 742 keys, IV 13 958 / 856, V 1 598 / 734.
   hvcc's own C for I has 704 `_sendMessage` functions: one per object, called from every sender ([Q1] [Q2]).
2. **Design, as built.** `build_queue` runs the SAME generation twice. Pass 0 is the flat program, unchanged except its
   bound (`MAX_QUEUE_FLAT_STMTS` = 1 000 000); every analysis keeps reading it (`QTarget::body`: the pending-slot fixed
   point, the timing bound, the flush check, `queue_ms_consts`), and every refusal is pass 0's own. Pass 1 (MEMO
   mode) generates each exact key ONCE as a `QProc` whose parameters are the message's run-time floats, with a
   `QStmt::Call` at every site. `share_plan` keeps a proc as a function iff it has >= 2 call sites and a flat size >=
   `OUTLINE_MIN_STMTS` = 4 (metro.pd's 2-statement tick tail, reached from the start bang and every tick, stays inline);
   every other call is spliced back (locals renamed). No outlined proc -> `sbody` None, `procs` empty: pass 0's plan
   and its flat IR. Otherwise `MAX_QUEUE_STMTS` = 50 000 bounds the SHARED program (an If = 1 + arms, a Call = 1).
   At every build `share_plan` CHECKS that pass 1 allocated the same cells / targets / delays / tables as pass 0 and that
   expanding every call gives pass 0's flat body (locals renumbered in definition order); a mismatch is an internal
   refusal. IR: one internal `void pdlang_q_p<j>(ptr base, ptr ctx, i32 ts, float x nparams)` per outlined proc; no IR
   mid-end runs, so calls stay calls. STATE-ABI unchanged (a proc holds no state). The reference machine runs the shared
   form (it is what the IR does); `QueuePlan::run_flat` runs the flat one for the unit-test cross-check.
3. **Why order and timestamps cannot change.** A send's generation depends only on (node, inlet, message): the rest of
   QSim's state is allocate-once (cells, targets, delays, tables, random cells) or read-only. A Call runs its whole body
   at the call site, depth first, as the inline expansion did and as hvcc's synchronous `cX_sendMessage` calls do
   ([Q2] [Q5] [Q6]); a body re-entered in one dispatch (`t b b` -> the same `s`) is two complete calls, the second seeing
   the cells the first wrote. A proc receives the dispatch's ts (QE::Now, Print, HostSend, Sched), as hvcc stamps each
   outgoing message with the incoming one's ([Q4] [Q6]). The queue (node order (ts, insertion number), FIFO ties, the
   drain [Q7], slots, flush) is untouched. The executable timed model (since deleted) is unchanged (read-only spec).
5. **Limits.** The outline threshold
   (4) and the >= 2-sites rule are heuristics, measured only on these patches (V's `.text` grew by 104 B). Deep chains of
   outlined calls use the C stack (at most MAX_DEPTH frames, as hvcc's nested sendMessage calls do; not measured on
   hardware). The flat program is still built for the analyses (bounded at 1 000 000 statements).

## 40. A sound bound on CONCURRENTLY pending `pipe` messages: exclusive gate pairs and a relational timing bound

Code: `crates/pdlang-control/src/control/` -- `exclusive_pairs`, `sched_count_ps` (Rule P), `timing_bound_rel` + `RelCtx` (Rule R),
called from `build_queue`'s pending fixed point; `timing_bound` (section 14a) takes Rule P's counts.

1. **What failed (measured on the tree before the change, with a baseline script and a scratch-only instrumentation of the proof).** FascinationMachine II's
   two swinger4 `pipe`s were refused by the run-time queue's pending proof for two reasons. (a) PATH-INSENSITIVITY: the
   metro dispatch reaches each pipe through five levels of sibling `If NonZero(Load a) / If NonZero(Load b)` pairs whose
   cells are always stored together as `a = (x == 0) != 0`, `b = x != 0`; `sched_count` / `pend_walk` add both siblings:
   2^5 = 32 per tick where hvcc schedules one. (b) RUN-TIME DELAY: section 14a's timing bound needs a constant pipe delay
   and a metro period written only by the loadbang; II's host bodies write pipe #1's delay `t / 8`, pipe #2's `t / 4` and
   the metro period `max(t * sr / 1000, 1)` from ONE local t (the `Tempo` value).
2. **Rule P (exclusive `__if` gate pairs).** A pair (a, b) of `__if` cells (not written by the signal side, written only by
   `Store`) is exclusive when the init values are not both nonzero and every store into either is one half of an
   ADJACENT couple Store(a, va) / Store(b, vb) in one statement list (only `Let`s between, none loading a or b) with va /
   vb never both nonzero: constants, or `y == 0` / `y != 0` of ONE local (Eq / Neq give exactly 1.0f / 0.0f; C `==` /
   `!=` are complementary for every f32 incl. NaN and -0). Then a and b are never both nonzero outside a couple, and no
   `If` sits inside a couple. `sched_count_ps` walks a body with a SET of (facts, count) states (facts = truths of pair
   cells now, local = cell associations while the cell is unstored, local truths): an `If` on a gate whose truth a state
   knows sends that state down one arm; an unknown gate splits the state (then: c != 0 and its partners == 0; else: c ==
   0); the arms' states are kept apart afterwards (not met), so two sibling Ifs on an exclusive pair are never both
   taken on one path; a store forgets the cell's facts and associations, a flush forgets everything; more than 512
   states are merged (common facts, largest count). It never exceeds `sched_count`. Used only in the timing bounds (c0, c);
   `pend_walk` (the count fixed point) is unchanged, so no bound that converged before moves.
3. **Rule R (relational timing bound).** For a delay X the count cannot bound, with ONE feeding delay M (as 14a):
   R1 Sched(X) and Sched(M) only in target 0 and M's own bodies, at most one Sched(M) on any path of target 0 and of each
   M body (one M chain: s_{k+1} = s_k + Dm_k); R2 no flush reaches X or M, M's bodies write neither delay; R3 the relation
   "Dx <= Dm" holds at the end of every body, by an abstract walk (Holds / Unk / PendX(base, scale) / PendM(base) / Bad)
   over the recognised writes -- X: SetMs of `base`, `base / k` (k > 0), `base * c` (c >= 0) or a constant; M: SetSamples
   of `max(base * S, 1)` with S = f32(f32(sr) / 1000) (a cell every store of which is `Sr / 1000`, stored at target 0's
   top level before the load, or inline); base = one local, or a constant (in target 0 a load of a not-yet-stored value
   cell is its init constant). A matched pair needs the same base and scale <= 1 - 1e-5; an X write of a constant <= 0
   (Dx = 0) holds against any Dm; two constants compare numerically; If arms must end in equal states (two Holds merge).
   Arithmetic (unit test `b77_rule_r_relation_brute_force`, hvcc's exact conversions [D2] [D5] [M1]): Dx <= Dm for scale
   <= 1 - 1e-5 and Dx < Dm for scale <= (1 - 1e-5) / 2, for every t and sr with t * sr / 1000 < 2^32. Bound: tick k's X
   messages are due at s_k + Dx_k <= s_{k+1}; on a tie they still queue behind tick k+1 (FIFO): pending(X) <= c0 + 2c, and
   c0 + c when strict (c0 / c = Rule P's counts of target 0 / the largest M body). A rule that cannot be shown leaves
   the refusal (QUEUE_SLOTS_REFUSAL, text unchanged).
5. **Limits.** The probe pi22 is on the TIMED static path, not the queue: its exploration over every sr > 0 finds a
   real 9-pending ordering (below ~50 Hz all 16 one-shot delays land on ts 0 and hvcc aborts), so it stays refused; the
   sample-rate floor (section 24) would admit it but would also admit a patch hvcc aborts on (not done). Rule R covers one feeder
   and the recognised write forms only; values with t * sr / 1000 >= 2^32 are undefined behaviour in hvcc's C
   conversions and not covered (pdlang's own conversion there is LLVM's `fptoui`, as for every run-time delay before).
   The 512-state cap and the 1e-5 margin are measured only on these patches.

## 41. The pending proof under the DECLARED host-parameter range: Rule I behind an internal switch

Code: `crates/pdlang-control/src/control/` -- `assume_param_range` (the switch), `Iv` (intervals), `range_facts` / `range_walk` (the
analysis), `sr_cells` / `range_writes`, `timing_bound_range` (Rule I), called LAST in `build_queue`'s pending fixed point
(after section 14a's `timing_bound` and section 40's `timing_bound_rel`).

1. **The switch.** `PDLANG_ASSUME_PARAM_RANGE=1` in the compiler's environment; anything else = OFF, and Rule I is never
   called. It is INTERNAL (no public flag, not an ABI contract -- STATE-ABI "Host parameters"; section 44
   makes the range assumption the default). It only decides whether a plan is built: Rule I adds no
   statement, cell, target or delay, and QDelay::bound is not read by the IR, so a patch accepted without it compiles to
   the same bytes with it (measured: compare-bin ON vs the base, below).
2. **The interval analysis.** A value is an interval [lo, hi] of f32 values (bounds held as f64, always f32 values or
   infinities) plus "may be NaN". The ONLY non-constant bounded seeds are the payloads of the host targets of PARAMETER_IN
   receivers (descriptor type 0) with a finite declared min <= max: [min, max]. Every other host payload (MIDI receivers,
   `@hv_event`, a range-less parameter), every env~ payload, Sr, Now, TabRead, the unops other than floor / ceil, pow,
   div / mod / %, and every cell the signal side writes or something other than `Store` writes, is unbounded. Transfer:
   rt_binop's semantics, the corners of + - * / computed IN f32 (one correctly rounded f32 operation is monotone in each
   operand wherever the exact one is, so its extremes over a box are the rounded corners; ADDENDUM 1: an outward widening
   made `ceil(20 * (1 - T))` reach 21), a divisor interval holding 0 gives TOP (hvcc's `k != 0 ? f / k : 0`), max / min
   cover the other operand when one may be NaN (fmaxf / fminf), comparisons are [0, 1], floor / ceil of the bounds. Target
   0 is walked once flow-sensitively from the exact init values (it runs to completion before any other body; a Flush in
   target 0 abandons the rule; an `If` whose operand's interval decides it walks only the taken arm, the readers of target
   0's intervals skip the other arm, whose locals the load never computes, and any other `If` joins its arms); every other body reads a cell as its end-of-target-0 value joined with every value any
   other body stores, to a fixed point over cells and delay-target payloads (the join of every Sched's payload), bounds
   still moving after 8 rounds widened to infinity. Unit test `b77_rule_i_interval_soundness_brute_force` checks the
   transfer against rt_binop on sampled pairs (corners, interior points, signed zeros, infinities, NaN operands).
3. **Rule I.** For a delay X every earlier rule refused, with ONE feeding delay M: I1 Sched(X) and Sched(M) only in target
   0 and M's bodies, at most one M message pending (Rule R1); I2 no flush reaches X or M; I3 X's delay is written only by
   SetMs (a pipe / del): hi_x = the largest of init_ms(X) and every write's hi; I4 M's delay is written only in metro.pd's
   form SetSamples(M, max(B * S, 1)) (S = sr / 1000, section 40's recognizer), at least once at target 0's top level, and
   lo_m = the smallest B.lo > 0 (a SetMs(M) refuses: a `del`'s Dm can be 0 at a low sr); I5 hi_x * 192 and hi_m * 192 <
   2^32 (hv_uint32_t's range for sr <= 192 kHz, as QUEUE_PERIOD_REFUSAL); no NaN. Then section 14a's window with x' =
   hi_x / 1000 (+1e-6) and alpha = lo_m / 1000 (-1e-5): pending(X) <= c0 + c * (max(0, ceil(2 x' / alpha) - 1) + 1) for
   every sr > 0 (c0 / c = Rule P's counts), accepted iff <= 8. It never admits a patch whose IN-RANGE behaviour exceeds 8:
   for any run whose host values all lie in their declared ranges the intervals cover every delay and period it uses, and
   the window argument bounds its pending count by the formula.
5. **What II would need beyond the range (analysis, not built).** T1 a restartable feeder (every Sched(d7) preceded by
   Clear(d7): one pending, consecutive dispatches >= the current delay apart); T2 an elapsed-time lower bound for `timer`
   (a stored ts loaded in a LATER metro dispatch is >= the metro's minimum period old; needs a path check and a target-0
   constant walk so the first load follows a store); T3 at a very low sample rate the spacing argument itself fails (d7's
   delay in samples is about floor(Dm / 4) of the metro's Dm, 0 once 250 ms * sr / 1000 < 4, i.e. below ~16 Hz), so a
   bound "for every sr > 0" needs a sample-rate floor as well. Measured on hvcc's own II with in-range events at 1 Hz ..
   48 kHz (an instrumented run): it never aborts; pipe #2 peaks at 2-3 pending (4 at 16 Hz) -- consistent with
   a small true bound, but no proof exists yet.
6. **Limits.** Rule I knows one feeder, SetMs writes for X and metro-form writes for M; it assumes every float sent to a
   parameter receiver (also in a 2..4-float list) is in range. Out-of-range input is outside the proof; pdlang does not
   clamp (hvcc does not either, [G4]).

## 42. A restartable feeder (T1) and a `timer` elapsed-time bound (T2): Rule T behind the same internal switch

Code: `crates/pdlang-control/src/control/` -- `restart_walk` / `restartable` (T1), `TCfg` / `TWalk` / `fold_points`
/ `decide_cond` / `meet_paths` and `range_facts_ex` (T2's pass-2 walk), `timing_bound_feeder_why` (Rule T), called LAST in
`build_queue`'s pending fixed point after section 41's Rule I, only with `PDLANG_ASSUME_PARAM_RANGE=1`; `QueuePlan::sr_floor`.

1. **T1, a restartable feeder.** A delay M is restartable when, walking every body path by path, every `Sched(M)` follows a
   `Clear(M)` with no `Sched(M)` between (target 0 and M's own dispatch bodies start "clear": nothing pending yet / the
   executing message is removed first, [D3] [D4]; every other body starts unknown; a `Flush(M)` or a `Call` refuses).
   Then at most ONE M message is ever pending, schedules and dispatches alternate, and consecutive M dispatches are at
   least the smallest value M's delay register holds at a schedule apart -- whoever schedules M (a `del` restarted by a
   metro's dispatch, and re-armed by its own body, as phoreo's `del`). Section 41's I1 (Sched(M) only in target 0 and M's
   bodies, one per path) is not needed.
2. **T2, an elapsed-time lower bound.** A TIMESTAMP cell c (every store anywhere is `Store(c, Now)`, in target 0 and in the
   bodies of ONE delay P; init finite <= 0; not signal-written) of a restartable metro P (every write in metro.pd's form
   `max(B * S, 1)`, B's pass-1 interval finite with lo_B > 0, target 0 writes it at top level before scheduling it): in a
   body of P, on a path where c was not stored before, `Now - Load(c)` is the time since target 0, an EARLIER P dispatch
   or the init, so >= Pmin = floor(lo_B r (1 - 1e-5)) samples; with hvcc's f32 timestamps ([T3] [T4], ts < 2^32: each
   `(float)` within 128) the `timer` quotient q = (Now - Load(c)) / (sr / 1000) ([T1] [T5]) is >= (lo_B (1 - 1e-5) - 257 /
   r) (1 - 1e-6) ms. PASS 2 of section 41's interval analysis seeds such a quotient with that bound (r at the floor,
   rounded down to f32) and walks only the decided arm of an `If` whose operand's interval decides it (NonZero of an
   interval without 0, BitsEq of a non-zero point or of a hash outside the interval; a zero point is +0 or -0), folding
   binops / unops of point operands exactly with rt_binop / rt_unop (both zero signs tried; libm ops not folded). Pass 1
   (Rule I's own facts) is unchanged, so no Rule I verdict moves.
3. **T3, the sample-rate floor, and the bound.** A `del`'s delay floor(v r) can be 0 at a low rate and the f32 timestamp
   rounding (256 samples) swamps Pmin when lo_B r is small: no spacing bound holds for every sr > 0. Rule T proves its
   bound for sr >= `TIMED_SR_FLOOR_HZ` (8000 Hz, section 24's floor; no new constant or flag) and records it
   in `QueuePlan::sr_floor` (not read by the IR). For X fed only by M (Sched(X) in target 0 and M's bodies, no flush of X /
   M, every X / M delay write a SetMs): pending(X) <= c0 + c (floor(rho) + 1), rho = hi_x r_F (1 + 1e-9) / (min(init_ms(M),
   v_lo) r_F (1 - 1e-9) - 1) (hi_x / v_lo from pass 2; the ratio decreases in r, so its value at r_F bounds every sr >= F;
   I5 as section 41), accepted iff <= 8. Below the floor the bound is not proven; the emitted `Sched` drops a message that
   finds no free slot / node (defined, never out of bounds) where hvcc's build asserts (STATE-ABI "Host parameters").
   Unit tests: `b77_rule_t_probe_bounds`, `b77_rule_t_restart_walk`, `b77_rule_t_decide_and_fold`,
   `b77_rule_t_elapsed_and_window_brute_force` (hvcc's metro / timer / ms conversions at sampled sr in [8 kHz, 192 kHz],
   timestamps near 0 and near 2^32).
6. **Limits.** Rule T knows one feeder M with SetMs-only delay writes (a metro-form M stays Rule I's), timestamp cells
   stored only as `Now` by target 0 and one metro P, and the `(Now - Load(c)) / (sr / 1000)` quotient form of hvcc's
   `timer`; timestamps wrap after 2^32 (not modelled, section 14). The bound holds for sr >= 8 kHz only.

## 43. A per-burst COUNTING bound (T4) behind the same internal switch: FascinationMachine II admitted and matching

Code: `crates/pdlang-control/src/control/` -- `T4Lit` / `T4V` / `T4Cell` / `T4St` / `T4Walk` (the
path walk), `t4_reset_walk`, `timing_bound_count_why` (T4), called LAST in `build_queue`'s pending fixed point after
section 42's Rule T, only with `PDLANG_ASSUME_PARAM_RANGE=1`; `QueuePlan::sr_floor` when a metro spaces the resets.

1. **Measured first (hvcc's own II).** A runner over hvcc's build (instrumented HvControlDelay.c / HvControlIf.c copies in scratch) on
   the two in-range event files of sections 40 / 41 and an adversarial in-range one (the metro at its shortest
   period, pipe #2 at its longest delay, `repetitions` = 14), at 48 / 16 / 8 kHz: phoreo's `del` (d7) bursts are up to 15
   schedules at one ts (2 trigger restarts + repetitions - 1 re-arms); swinger4 #2's pipe spigot is reached once per d7
   dispatch and opens on exactly every 4th (`DDDgDgDGDgDgDgDG...`); pipe #2 peaks at 3 (at most 3 schedules in any 137.5 ms
   window). A seeded random search (600 in-range inputs, 6 s each, 48 kHz and 8 kHz) peaked at 4, never aborted.
2. **The rule.** For a delay X that every earlier rule refused: one feeding delay M (Sched(X) only in M's bodies, no flush,
   M restartable: section 42's T1). A forward walk of M's flat bodies carries a SET of path-states (as Rule P's
   `sched_count_ps`, with Rule P's exclusive-pair facts, so sibling gated copies are never both taken on one path; more
   than 512 states are joined, soundly): per local an abstract value (a point, a cell's entry value `Old(c)`, `Inc(c)` =
   `Old(c) + 1`, `Phase(g, m)` = `ModBi(Inc(g), m)`, a 0 / 1 `Bool` of a literal), per cell stored on the path its value,
   the literals the taken arms assert (`Inc(c) <= R`, R's largest value from Rule I's pass-1 interval; `Phase == v`, v an
   integer with |v| < |m| -- an arm comparing a phase with a value it cannot hold is unreachable, [Q5]). Required: every
   re-arm Sched(M) under a `Inc(C) <= R` literal with C holding its increment; every store into C (and into the gate counter
   G) in M's bodies the one increment of the path. Resets: every other body that stores C or schedules M is target 0 or a
   body of ONE metro P (section 42's T2 conditions on P), stores only integral constants into C and schedules M only after
   one (`t4_reset_walk`; kmin = C's smallest value at the end of such a path). Then <= J = max(1, floor(R_hi) - kmin + 1)
   M dispatches between two resets; a closed window of X's longest delay W holds <= n_e = floor(rho) + 1 resets (rho =
   hi_x r_F (1 + 1e-9) / (lo_B r_F (1 - 1e-5) - 1), the ratio at the 8 kHz floor bounds every higher rate; n_e = 1 without
   a metro), so <= N = (n_e + 1) J dispatches; with the gate (every Sched(X) witnessed by `Phase(G, m) == v`, G
   incremented at most once per dispatch and stored nowhere else, its f32 values consecutive up to 2^24 -- T4 refuses a
   gate a saturated counter would always pass) at most ceil(N / |m|) of them send: pending(X) <= c_x ceil(N / |m|)
   (else c_x N), accepted iff <= 8. Assumptions: none beyond Rules I / T's (the declared ranges, E1; the 8 kHz floor when
   a metro spaces the resets). Unit tests: `b78_t4_probe_bounds`, `b78_t4_walk_gate_and_rearm`, `b78_t4_reset_walk`,
   `b78_t4_counting_brute_force` (> 100 000 cases: ModBi hits among consecutive f32 increments incl. 2^24 saturation and
   negative counters, and random reset / dispatch schedules vs the window bound).
3. **FascinationMachine II: admitted and MATCHING.** With the switch ON T4 bounds pipe #2 (node 3145747) by 7 (C = phoreo's
   counter, R_hi = 14, kmin = 1 -> J = 14; P = the swing metro, lo_B = 250 ms, hi_x = 137.5 ms -> rho 0.55, n_e = 1 ->
   N = 28; G = swinger4 #2's counter, m = 4 -> ceil(28 / 4) = 7). Every other delay was already proven; all three emits
   succeed. `ci/run.sh fm` ON then stops at the HARNESS: `param_vectors.hvcc_seeds` cannot map the two `noise~` (one in each
   `fmperc~` instance: same (kind, range) class) and pdlang refuses without seeds. A parity script for II maps
   them from hvcc's own C (each instance's constructor block holds its distinguishing creation args) and runs fm_report's
   parity row unchanged otherwise: **PARITY MATCH natH descN arm=OK aN=inf wasmE aW=inf** on all three in-range event
   files; the swapped seeds (control) MISMATCH at 16.6 / 19.9 / 18.2 dB. Informative bench
   (11 reps): pdlang 201.7 ns/sample vs hvcc -O2 112.7 (ratio 1.79, pdlang SLOWER), bytes
   identical; ARM `.text` pdlang 78 812 B vs hvcc 60 468 B (1.30). Not gated (the default does not change before E1).
5. **Limits.** T4 knows one reset counter (constant resets in target 0 / one metro's bodies, one `+ 1` per dispatch, a `<=`
   / `<` guard), one modulo gate counter (`% m` against an integer, through a `sel` arm or spigot cells set by it), M bodies
   without flushes or calls; the per-path state set is capped (512, then joined). The bound holds for sr >= 8 kHz when a
   metro spaces the resets. The fm harness does not map repeated-abstraction seeds (not done): the parity script's
   mapping is II-specific (it reads the two `fmperc~` instances' creation args).

## 44. The declared host-parameter range becomes the DEFAULT: a host contract

1. **The contract.** A host parameter's declared range is a host contract;
   compile-time proofs may use it; input outside it is undefined behaviour, as in hvcc; emitted code and ABI unchanged;
   range assumption is the DEFAULT, not an opt-in. The sample-rate floor is a separate point.
   The contract is written in `docs/STATE-ABI.md` ("Host parameter ranges are a host contract").
2. **The flip.** `control::assume_param_range()` is true unless the compiler's environment holds
   `PDLANG_ASSUME_PARAM_RANGE=0` (`range_switch_from`: only `"0"` opts out; unset or any other value = ON). Sections 41-43's
   Rules I / T / T4 therefore run by default, in the same place in the pending-proof chain (last, only for a delay every
   earlier rule refused). The opt-out is INTERNAL and measurement-only: no public flag, not part of the ABI. The 8 kHz floor
   (`TIMED_SR_FLOOR_HZ`, `QueuePlan::sr_floor`) is unchanged. Unit tests keep setting the switch per thread; two new tests
   (`e1_range_contract_is_default`, `e1_default_bounds_rule_i_probes`) pin the default.
5. **Limits.** The contract covers PARAMETER_IN receivers with a finite declared range only; an out-of-range host value is
   undefined (no clamp is emitted; what the emitted queue then does is not measured). The proofs' own limits (sections
   41-43: j76a, j78c conservative refusals) are unchanged. The structural seed check needs a numeric creation argument
   that differs between instances, appearing in the instance's block before its random; instances with identical
   arguments stay unmapped (an error row).

## 45. A control `phasor~`'s phase inlet from any queue route, and a `clip~` whose thresholds take control edges

Of the 22 library patches that list "a control edge into a signal object the queue does not drive", seven are blocked by a control edge into the PHASE
inlet 1 of a control `phasor~` (ACID_Groovebox, _LICH_Margot_Chorus, modulAtron, PhaseClocks, Holdstill, SlowCollapse,
ChiptuneGroovebox).

1. **What hvcc does.** `phasor~` is `@hv_obj phasor $1` (CS01). `HLangPhasor.reduce` picks the form from inlet 0 ALONE: a signal
   there is `__phasor~f`, anything else (a control edge, or no edge) is the k-rate `__phasor_k~f` (CS02), whatever feeds the
   phase inlet. `sPhasor_k_onMessage` reads a message only when its element 0 is a float (a bang, a symbol, a list's other
   elements are never read, CS05 CS12): inlet 0 sets the increment `(int32)(f * (2^32 / sr))` with the run-time sample rate and
   keeps the phase (CS04), inlet 1 sets the phase to `(uint32)(p * 2^32)` after `while (p < 0) p += 1; while (p > 1) p -= 1;`
   (CS05 CS06 CS07). The output sample is the phase word shifted into a float mantissa, THEN `phase += inc` (CS08); a queued
   message stamped t runs before the signal functions of sample t (CS09 CS10).
3. **The change (small, because the mechanism existed).** `q_phasor_target` admits control edges into inlet 0 and inlet 1;
   `q_has_phase_edge` covers a `phasor~`, so `build_queue` allocates its phase cell pair; `qsim.rs` already routed an `osc_cell`
   node's inlet 1 to `phase_msg`; the signal side (`lower/abi.rs` `phase_words`, `rt.rs`) is generic over the phase slot and needed
   no edit. A host-less patch (a `metro`, a `del` chain, a counter) enters the queue through `c63_queue_entry`, which now also
   admits a patch with a queue-driven `phasor~` (the corpus-errors row r60_02 retired: lowered + MATCH, audio inf / inf). Its
   phase messages follow Rule E above: a constant as `SetBits`, a value only known at run time (a host parameter straight into
   inlet 1) as `HvPhase`, phase 0 where hvcc's C is undefined (the OWL library patch modulAtron, MATCH). A signal edge into either
   inlet still means `__phasor~f`, which is not queue-lowered. This is hvcc mode's rule: the pd modes lower every float as Pd
   does (section 89).
4. **`clip~` (the further target).** libs/pd/clip~.pd is `inlet~ -> [min~ $2] -> [max~ $1] -> outlet~` with inlet 1 into the max~'s
   right inlet and inlet 2 into the min~'s (CS20). `control::expand_clip_controls` (before `insert_binop_vars`, at the three places
   that run the front-end rewrites) turns a `clip~` with control edges into inlet 1 / 2 (signal edges only into inlet 0, numeric or
   absent arguments) into that pair: the clip~ box becomes the `max~` (same index and outlet edges), a new `min~` is appended;
   `insert_binop_vars` then gives each right inlet its message-driven `sig~ <arg>` (hv2ir's `fc`, CS21-CS23), the section 27
   queue target. The static loadbang schedule takes the same shape (c95l). Every other `clip~` is returned unchanged.
6. **Limits.** A `phasor~` whose phase is a run-time value was refused here (c95n, modulAtron and SlowCollapse's `r` -> inlet
   1), and a host receive WITH an in-patch sender into inlet 1 lost its host input with the host-input warning (c95i); both lower
   now (Rule E, `HvPhase`; c95n is `tests/cases/hvphase.mk`'s `hvph_c95n_runtime_phase`). `lop~` / `hip~` inlet 0, `osc~` inlet 0 fed by `r` / `random`, `adc~`,
   `delwrite~` and `tabwrite~` inlets keep their refusals (`delread~`'s delay-time inlet lowers since: section 37
   item 8).

## 46. The pd-mode pending bound: a pool sized to the proof, Pd's ms periods, the phase split

Code: `crates/pdlang-control/src/control/pipebound.rs` (`delay_slot_count`,
`pd_writes`, `pd_windows`, `pd_dispatches`), `build_queue`'s pending fixed point, Rule I (`timing_bound_range`) and T4
(`timing_bound_count_why`) with `pd = Some(sample clock)`, `queue_gen.rs` / `queue_init.rs` (`sl_word`). hvcc mode is
unchanged (C3): `pd = None` takes every hvcc path as before, and every hvcc pool stays 8 slots.

1. **Why.** Pd's `pipe` and `delay` keep any number of pending messages (`x_time.c`: `pipe` holds a list of `hang`s);
   hvcc's `__delay` has 8 slots (`HvControlDelay.c:61`). In libpd / pdlang mode the 8-slot limit is not Pd's, so a
   delay's pool is `max(8, bound)` slots (`QDelay::slots`), its bound proven by the same rules, accepted up to
   the pool cap (`PD_DELAY_SLOTS_MAX`, 256 by default, `--max-pending-messages=<n>`). A delay that no timing rule
   bounds keeps its counting bound if that is at most the cap. A
   flushed delay keeps 8 (the counting walk dispatches a flush 8 times). A flush only lowers its delay's pending count
   when the flushed bodies touch neither the delay nor a delay that schedules on it (no schedule, flush or period
   write, directly or through a flush): such a delay takes the timing rules' bound of the plan without its flushes
   (`build_queue.rs` `flush_dropped`; a metro-fed flushed `pipe` or `makenote` is bounded as unflushed; hvcc mode keeps
   its refusal). A flushed delay no timing rule bounds takes the count of the messages ever scheduled on it, when
   that is finite and at most 8 (`bounds.rs` `feed_total_bound`: target 0 runs once, a delay's target once per
   message scheduled to it, a host, `env~` or GUI target any number of times; a target that reaches itself through
   its feeders, or a schedule in a loop or a procedure, leaves it unbounded): a pending message was scheduled before,
   and a flush only sends pending ones early, so a `pipe` or `makenote` fed from loadbang-started `del`s is bounded
   (docs/DESIGN-delay.md; hvcc mode keeps its refusal). A flushed delay fed both by such finitely-run targets and by
   a periodic feeder (a `metro`, a self-rearming `del`) takes the finite targets' feed total plus the smallest bound a
   timing rule proves on the plan with every `Sched` of the delay in a finitely-run target removed (`bounds.rs`
   `split_feed`, `build_queue.rs` `bq_split_feed_bound`), read without its flushes (`flush_dropped`), when the sum is
   at most 8: every pending message came from one kind of feeder, and the removed schedules change nothing the rule
   reads about the periodic one. Two periodic feeders (no timing rule takes a delay fed by two delays) or a sum above 8
   stay refused. Above the cap, or with no bound, the delay
   keeps a capped pool of the cap's slots (`delay-pool-cap`, docs/DESIGN-delay.md section 11), or, flushed, the patch
   is refused with `QUEUE_PD_SLOTS_REFUSAL` (its own text, naming the cap in force; hvcc mode keeps
   `QUEUE_SLOTS_REFUSAL` for a flushed delay and caps every other at hvcc's 8, dropping silently). Every pool that fitted
   in 8 keeps its layout: libpd mode's IR is byte-identical on every row the base compiled.
2. **Pd's periods.** A pd-mode `metro` (`pd_metro_text`) and `delay` set their period in ms (`SetMs`),
   not in metro.pd's `max(1, B * sr / 1000)` samples, and start at their creation ms `p0` (a bare `metro` is 1 ms,
   `metro_ft1`) with no target-0 write. Rule I and T4 read those writes in pd mode, and only writes on a FEASIBLE path
   count: `pd_writes` walks each body with the interval facts (pass 1), decides an `If` when its operand's interval
   does, and refines a local that loads a cell the same body stored earlier on the path, plus comparisons the
   intervals decide (`cmp_iv`). FascinationMachine II's metro clamp (`moses 0` / `sel 0` -> `1`) is then dead under
   the declared Tempo range, and its period is >= 250 ms.
3. **The phase split.** `p0` = 1 ms alone gives a window of hundreds of dispatches. When every feasible path that
   writes X's delay also writes the feeder's period (`coupled`, a 2-bit path state per body), X's pending messages
   split: those sent while X still has its creation delay `x0` are pending only within `x0` of their send, and the
   feeder's dispatches there are at least `min(p0, lo_w)` apart; those sent later are pending within `hi_x` of their
   send, and every dispatch after the feeder's first period write is at least `lo_w` after the previous one (a
   dispatch re-arms with the period in force then; Pd's period inlets never reschedule). The bound adds the two
   windows' bounds (Rule I: `c0 + c (n_A + n_B)`; T4: one `ceil((n_e + 1) J / m)` per window). Uncoupled, one window
   uses `min(p0, lo_w)`.
4. **The window count** (`pd_dispatches`): libpd mode's times are exact Pd logical times, so at most
   `floor(W / L) + 1` dispatches L apart lie in a closed window of W ms (a 1e-6 relative margin for f32 ms in f64).
   pdlang mode's `sample-clock` rounds each time by at most one sample: `floor((W r + 2) / (L r - 1)) + 1` at r = 8
   samples / ms, decreasing in r, so it holds for every sr >= 8 kHz (`QueuePlan::sr_floor`).
5. **FascinationMachine II.** swinger4 #1's `pipe 0` (fed by the bare metro through tonic): Rule I, x0 = 0, lo_w = 250
   ms, hi_x = 68.75 ms, windows 1 + 1, bound 1 + 1 x 2 = 3 (8 slots). swinger4 #2's `pipe 0` (fed by phoreo's `del`
   bursts): T4, J = 14, gate m = 4, windows 1 + 1 (hi_x = 137.5 ms), bound 7 + 7 = 14 (a 14-slot pool). Vanilla Pd
   holds at most 1 / 2 / 4 there (bench / Tempo 0 / section 43's adversarial events), and pdlang's pipe in / out print
   trace equals Pd's in every case.
6. **Limits.** The rules that prove <= 8 only (Rule R, section 16's timing bound, Rule T) are unchanged and give at
   most 8 in pd mode too. The pipe's pool is unrolled in every `Clear` / `Sched` / `Flush` site, so code grows with the
   pool (64 at most). The bound needs the declared host ranges (Rule I's host contract, section 44).

## 47. Vanilla Pd's `value` / `v` in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d `src/x_connective.c:1572-1708`): every `value <name>` box points at ONE float per
name, the `vcommon` that `value_get` creates at 0 for the name's first box and `pd_bind`s to the name. A float sets it
(`value_float`, no output), a bang outputs it (`value_bang`); a list goes through `pd_defaultlist` (no atom = bang, one
float = float) and a longer one through `obj_list`, which gives atoms 2.. to the box's extra inlets (a named box has
none) and its first atom to the float method. A float sent to the name (`[s]`, a `;` part, a host message) reaches the
`vcommon`'s float method among the name's receivers, newest binding first; any other message to the name is Pd's "no
method" post and changes nothing.

How pdlang lowers it (hvcc mode keeps its refusal: hvcc has no `value`):

1. **Route.** After each box's shape check (`pd_value_shape_refusal`), a libpd / pdlang-mode patch with a `value` /
   `v` box builds on the static loadbang schedule when every input of its chain is a loadbang-time constant, and on the
   run-time queue otherwise (`ControlPlan::build_on_stack_lift`, beside the message-driven table objects). The static
   try is `ControlPlan::pd_value_static_plan`: the build modelling the lifted classes (`observable_values` keeps a named
   box and a `vcommon` there, each box of a name reaching the others and the control `expr`s that read the name, and an
   `expr` that stores into a name reaching its boxes), run through the routes a patch with no `value` box takes. Its plan
   is taken only when it is the static schedule's: a patch it refuses, builds with no plan, or sends to another route (a
   `metro`, a `del` the schedule does not fold, a receive exposed to the host, an `array`, a `text`, ...) takes the queue
   with every text unchanged (rows p154b_metro, p154g_send, p154k_hostsent). On the static schedule `Sim::pd_value_send`
   (sim.rs) keeps one float per name (`Sim::pd_values`, 0 until stored) with Pd's bang / float / list rules below; a
   symbol, a `send`, a `symbol2`, a non-float message to the name's `vcommon` or a message from a dispatch the schedule
   does not fold is refused there, so the queue takes the patch. A control `expr` reads a name a `value` box has as the
   name's float and a `NAME = e` store sets it (`Sim::expr_obj`, ctlexpr.rs). A message into a signal object that the
   queue does not lower is refused with `PD_VALUE_COUPLING_REFUSAL`. A loadbang chain into a `lop~` cutoff or a `vcf~`
   q stays on the queue, as the same message with no `value` does (the static schedule has no such target).
2. **One cell per name.** The queue (`QSim::send_inner`, qsim.rs) keys the cell on the NAME: it is the cell of the
   name's first-created box (`pd_value_cell_node`, lowest `pd_bind_serial`), 0 at creation. `$0-` names are already
   per instance (pdtree substitutes `$0`), so two abstraction instances get two cells and two boxes of one plain name
   in any sub-patch or abstraction share one. A bang is a `Load` and an outlet-0 float; a float (or a list's first
   float) is a `Store` with no output.
3. **The name's binding** (`lower_pd_values`, desugar.rs, the last step of `desugar_gui` in the pd modes). For every
   name that an in-patch `[s <name>]` / `[send <name>]` sends to (a `;` part is one after `lower_pd_sends`), a generated
   `[r <name>]` feeds a `@pd vcommon <name>` node; the receive carries desugar_gui's body tag naming the first box, so
   `pd_bind_serial` binds it where Pd creates the `vcommon` and the bus calls it in Pd's newest-first order among the
   name's other receivers (probe p154g: a receive created after the first box reads the old value, one created before
   reads the new one). The `vcommon` stores a float or a one-float list and does nothing for any other message. A
   name with no in-patch sender gets no receive, so no host receiver is added for it (a host can still set the value
   through any user `[r <name>]` -> `value <name>` chain).
4. **Refused** (each text names `value`): a box with no name (Pd's renaming right inlet, `value_symbol2`;
   `PD_VALUE_RENAME_REFUSAL`), arguments that are not one plain symbol name (`PD_VALUE_ARGS_REFUSAL`), a connection into
   a named box's inlet 1 (`PD_VALUE_INLET_REFUSAL`), a `send` message (`PD_VALUE_SEND_REFUSAL`) and a symbol or any
   other selector, `symbol2` included (`PD_VALUE_SYMBOL_REFUSAL`).

Tests: the p154 probes vs libpd (rows of `tests/cases/vanobj.mk`), the static-schedule rows `tests/cases/valstatic.mk`,
the unit tests `crates/pdlang-control/src/control/value_tests.rs` and `valstatic_tests.rs`.

## 48. Vanilla Pd's `switch~` without reblocking in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d, the archive of `docs/TOOLCHAIN.md`, sha256 checked):

- `switch~` is `block~`'s class made by `switch_new` with `x_switched = 1`, `x_switchon = 0` (`src/d_ugen.c:254-261`):
  its canvas starts switched OFF. `block_float` (`:263-274`) sets `x_switchon = (f != 0)`; a list reaches it through
  `obj_list` (its first atom), as a float into a `sig~` does.
- `ugen_done_graph` (`:1063`, `:1100-1174`): a second `block~` / `switch~` in one canvas is Pd's "conflicting block~ and/or
  switch~ objects in same window" (`:1106-1108`); a canvas reblocks when its block size, overlap or resampling differs
  from its parent's (`:1155-1158`), and a TOPLEVEL always counts as reblocked (`! parent_context`), with period and
  frequency 1. A switched or reblocked canvas gets `block_prolog` before its objects and `block_epilog` after them
  (`:1276-1278`, `:1333-1334`).
- `block_prolog` (`:301-321`): while off, it jumps past the canvas's code (`w + x_blocklength`), so none of its objects
  (nor any sub-canvas inside it) runs and their state does not advance. Not reblocked, `block_epilog` (`:323-338`) jumps
  over the outlet epilog while on; the epilog of a switched, not reblocked `outlet~` is `dsp_add_zero` on the parent's
  signal (`src/g_io.c:667-676`), so it runs only while off: the canvas's `outlet~`s give zeros. While on, `outlet~`
  copies the canvas's signal out (`voutlet_dsp`, `x_justcopyout`, `g_io.c:527`, `:587-589`); an `inlet~` borrows the
  parent's signal (`vinlet_dsp`, `:177-181`). On the root canvas the skipped code includes `dac~`, so nothing is added
  to Pd's output.
- `block_bang` (`:276-296`): a bang while off, with DSP running, runs the canvas's code ONCE, at once, from the
  ugen after the prolog (`x_chainonset`, `:1278-1279`; `dsp_add` leaves the next routine's slot at `size - 1`, `:365-386`)
  until `block_epilog` returns 0 (`x_return`); a bang while on, or with no DSP chain, only posts an error. During a
  patch's load the chain is freed (`glob_evalfile` suspends DSP around `pd_doloadbang`, `g_canvas.c:2277-2289`;
  `canvas_suspend_dsp` -> `ugen_stop`, `d_ugen.c:691-696`), so a loadbang's bang does nothing. A bang's outputs are
  zeroed again at the next tick (the epilog); libpd clears its output buffer before each `sched_tick`
  (`z_libpd.c:181-195`), so a root-canvas `dac~` sum made by a host bang is lost and one made in a clock callback
  (`sched_tick`, `m_sched.c:365-389`) is heard.
- `set` (`block_set`, `d_ugen.c:169-221`) reblocks.

How pdlang lowers it (`crates/pdlang-codegen/src/lower/switch.rs`; hvcc mode keeps its section 16 refusal: hvcc has no `switch~`):

1. **Checks, then a hidden `sig~`** (`lower_switches`, the first step of `lower::build_graph_module`). Each `switch~`
   is checked (refusals below) and becomes a `sig~` with no argument, its incoming control edges kept: its cell is 0
   (off) at load and every control route that sets a `sig~` (the static loadbang schedule, the run-time queue, a host
   receive) sets it with Pd's timing for a `sig~` (`block_float` and `sig~` both act at the next DSP tick): the start
   of the tick holding the message in libpd mode; in pdlang mode a host message at its own sample (`sample-clock`,
   `docs/DESIGN-compat.md`). `Patch::switched` maps the canvas id to the node.
2. **The gate** (`Signal::Gate`, `lower::switch::gate_spec` / `gate_root`): the resolver makes each signal `outlet~`
   of a switched canvas (and, on the root canvas, `dac~`'s two channels) a gate over the canvas's exits: every
   `outlet~`'s signal, the hidden `sig~`, the parent's signals into its `inlet~`s. `eval_node` lowers the flag and the
   inputs, then all exits in one branch taken while the flag is non-zero, each a phi with 0.0 (a node two `outlet~`s
   share advances once); the canvas's own nodes leave the memo. A switched-off canvas therefore outputs zeros and its
   kernels' state stays where it was. The flag is a load of the `sig~` cell each sample, which LLVM can keep out of
   the run.
3. **A bang** is ignored by the hidden `sig~` (a float only). That equals Pd only where the bang cannot be seen, so a
   source that may send one is accepted only (`bang_safe`) when the canvas holds no state (`osc~` `phasor~` `noise~`
   `tabosc4~`, a filter, writer, receive, `print~`, `snapshot~`, `env~`, `threshold~`, `tabwrite~`, `catch~`, `line~`,
   `vline~`, `delwrite~` or C external of item 4) and is not the root, or on a stateless root canvas when only the host sends it (an `[r]` whose name no other box
   mentions). A float-only source is accepted everywhere: a message box of one number, `f` / `int` / `tgl` / a control
   binop's outlet 0, a `trigger` `f` outlet, `loadbang` (its bang comes during load), and a `pipe` outlet whose
   creation slot is a float (`pipe_new`, `src/x_time.c:437-514`: the last argument is the delay, each one before it a
   slot with an outlet of its own, `outlet_new(.., &s_float)` for a number or a symbol other than `s...` / `p...`, one
   float slot when there is none; `hang_tick`, `:530-560`, sends a float slot with `outlet_float` only), as ELSE's
   mixers switch off through `[0( -> [pipe 50]` (libpd, `tests/cases/swext.mk`: on, off 50 ms after the `0`, on, off,
   exact and trace-exact in both pd modes). A symbol or pointer slot's outlet is refused; the run-time queue builds
   `pipe` with at most one argument, so a `pipe` of several slots passes this check and is refused by the queue's own
   text.
4. **The classes a switched canvas holds** (`switch_signal_ok`), with the signal lets and, on the root canvas, `dac~`:
   each is lowered only through `eval_node`, so the gate's branch holds all of its per-sample work, and while the
   canvas is off nothing of it runs, as Pd skips its perform routine.
   - the generators and arithmetic `osc~` `phasor~` `noise~` `sig~` `*~` `+~` `-~` `/~` `max~` `min~`
     (`BASE_SIGNAL_OK`, the base the regions of `unit/region.rs` share). A message into a generator is its method,
     which Pd runs whether or not the canvas runs, while its perform, which steps the phase, is skipped while off
     (`src/d_osc.c`: `phasor_ft1` and `osc_ft1`, `:120-123`, `:268-276`, set `x_phase`; a float into the left inlet
     sets the scalar frequency `x_f`, `CLASS_MAINSIGNALIN`, `:129`, `:282`; `noise_float`, the `seed` method,
     `:406-410`, sets the state): the first tick on again starts from what
     the message set (libpd, `phasor~ 77.7` switched off at 100 ms and on at 300 ms, phase 0.25 and frequency 131.3
     sent at 200 ms: 0.25 at the first sample on, where a phase run on while off would be at 0.38). A message-driven
     `osc~` / `phasor~` is a control signal whose sample the block loop makes before the graph, outside the gate
     (the static schedule's `kph` / `kosc`, the queue's `inc_words` / `phasor_words`), so that loop's step is a branch
     taken only while the canvas's flag is on (`CtlRt::osc_gates`, from `switch::switched_osc`; `abi.rs`
     `osc_gate_on`, the nest's flags as for a `line~`): its phase and Pd's per-tick count hold while off, and it
     counts its own samples (no tick run). A message's write to its phase or increment cells is unchanged. A
     `noise~`'s `seed` is applied when its kernel next runs, inside the gate, which is where Pd's perform first reads
     it;
   - the per-sample maths, with no state, block count or per-block cache: `clip~` `wrap~` `abs~` `sqrt~` `rsqrt~`
     `q8_sqrt~` `q8_rsqrt~` `cos~` `mtof~` `ftom~` `dbtopow~` `powtodb~` `dbtorms~` `rmstodb~` `exp~` `pow~` `log~`
     (`SWITCH_MATHS`);
   - the filters `lop~` `hip~` `bp~` `vcf~` `slop~` `rpole~` `rzero~` `rzero_rev~` `cpole~` `czero~` `czero_rev~`
     `biquad~` `samphold~` (`SWITCH_FILTERS`): each steps its slot only when evaluated, so it freezes while the canvas
     is off. A filter whose Pd perform flushes its state at the block's end counts its own samples inside the gate
     (`PD_TICK_RUN_KEY` is taken out of the cache there, `eval.rs` `eval_gate`), so the flush falls after every 64
     samples the canvas runs, as in Pd. A control message into one (a cutoff, a q, `clear`, a `biquad~` list, a
     `samphold~` `set` / `reset`) sets a cell or a count carrier the filter reads when it next runs, which is what Pd's
     method, run at once, leaves for the next perform. A filter is state for item 3;
   - the table readers `tabreceive~` `tabread~` `tabread4~` (`SWITCH_READERS`): each reads its table at the sample it
     runs;
   - in a sub-patch canvas (not the root's, whose gate covers only `dac~`), the signal writers `tabsend~` `s~` /
     `send~` `throw~` (`SWITCH_SINKS`) and the receives `r~` / `receive~` (`SWITCH_RECEIVES`). A writer reaches no
     `outlet~`, so its input is one more exit of the canvas's gate, keyed by the writer (`gate_spec`), and every read
     of what it writes (a root `tabreceive~`, `r~` or `catch~`, and the writer's 64-sample ring when a reader runs
     before it in Pd's DSP order) reads that exit (`resolve::resolve_signal`). Pd's off state, as libpd renders it
     (each patch switched on at load, off at 50 ms, on at 120 ms): a `tabsend~` or `s~` leaves its table or buffer as
     its last tick on wrote it, so its root reader repeats that one 64-sample block while off (peak 0.084 of 0.1, the
     off span 64-periodic); a `throw~` adds nothing to its `catch~` (a root `catch~` also fed by a root `osc~` holds
     only the `osc~`'s part, peak 0.100 of 0.200); an `r~` in the canvas reads nothing (its `outlet~` gives zeros)
     while the root `s~` and its `osc~` run on. So a `throw~`'s exit is 0.0 while off, and a `tabsend~`'s or `s~`'s
     (`SWITCH_HOLDS`) is its ring's point of the sample, which the ring stores again (`srp.tab_ring` with the writer
     as its own reader, seeded at the sample start under `tabrecv_ring_key(writer)`; `eval_gate` takes it for the
     phi): while off every tick reads the last tick on. The writer outside the canvas that a receive or
     `tabreceive~` there reads at its own sample is evaluated before the branch (`gate_spec`'s inputs), so its sources
     run whether or not the canvas is on, and once a sample. A writer or receive makes the canvas stateful for item 3;
   - in a sub-patch canvas, `print~` (`SWITCH_PRINTS`). Pd posts no block while the canvas is off, and a `bang` then
     only sets its count (`print_bang`, `src/d_misc.c:63-66`), so the first tick on again posts its block
     (`print_perform`, `:22`; libpd: a bang at 100 ms, off, posts at 401.333 ms, when the canvas is on again). Its
     input is an exit of the gate keyed by the box (`build.rs`'s queue `print~` inputs), and its per-sample kernel
     call, which stages the sample and posts the block at the tick's last one, is taken only while the gate's flag is
     on (`abi.rs`): its stage and post wait for the canvas, and its count holds the bang;
   - in a sub-patch canvas, the signal -> control objects `snapshot~` `env~` `threshold~` on the run-time queue
     (`SWITCH_SIGCTLS`). Pd skips their perform while the canvas is off (`src/d_ctl.c`): `snapshot_tilde_perform`
     (`:454-463`) stores the block's last sample and its bang outputs the stored value whatever the DSP state
     (`snapshot_tilde_bang`, `:480-483`); `env_tilde_perform` (`:654-690`) adds the block into its window sums and,
     when its period count runs out, sets the clock that outputs (`clock_delay(x->x_clock, 0L)`, `:687`);
     `threshold_tilde_perform` (`:804-840`) spends its dead time a tick at a time and sets its clock at a crossing,
     while its `set` and right-inlet float (`:776-794`) set its fields at once. So while off a `snapshot~` answers
     each bang with the value its last tick on stored, and an `env~`'s sums and period count and a `threshold~`'s
     state and dead time freeze and neither outputs; the first tick on again goes on as if no time had passed (libpd,
     each canvas on at load, off at 100 ms, on at 300 ms: `[phasor~ 5] -> [snapshot~]` banged every 10 ms prints
     0.499895 from 100 ms to 300 ms and 0.546562 at 310 ms; `[osc~ 100] -> [env~ 256 128]` prints every 2.667 ms up
     to 94.488 at 100 ms, then nothing until 98.6039 at 302.667 ms, its value at 22.667 ms). The queue takes each
     one's output when its kernel produces it (the pd-mode kernels hold all of the perform's state in queue cells
     and queue its clock at the tick's last sample at Pd's time), so gating the kernel gives Pd's times: each one's
     input is an exit of the gate keyed by the box (`build.rs`'s queue `snapshot~`, `env~` and `threshold~`
     inputs), and its per-sample kernel call is taken only while the gate's flag is on (`abi.rs`). The block loop's
     split kernels (`PdTickParts`) are not used for a switched one: a switched `snapshot~` keeps its per-sample
     kernel, and a switched `env~` or `threshold~` keeps every `env~` and `threshold~` of the patch on theirs, so
     their clocks keep their per-sample call order. A switch by a host float (`[r sw] -> [f] -> [switch~]`) or by a
     queue message takes the same gate; an `[r]` straight into the `switch~` may bang it and is refused (item 3);
   - in a sub-patch canvas, `tabosc4~` (`SWITCH_TABOSCS`; outside a switched canvas a sub-patch `tabosc4~` stays
     refused, `eval/tabsig.rs` `pd_tabosc`). Pd skips `tabosc4_tilde_perform` while off, so its phase holds and the
     first tick on again starts where the last tick on left it (libpd, a `sig~ 330` into it over a root 515-point
     sine: 0 while off, the first tick on again 0.0980 of 0.1, then 0.1000). Its slot keeps its phase and its own
     place in Pd's tick, which step only when it is evaluated, and the gate takes tick runs off inside its branch, so
     it counts its own samples there. A phase message into it (`tabosc4_tilde_ft1`, `src/d_osc.c:535-538`, sets
     `x_phase` at once) waits in its queue cells for a tick start of the slot (`eval/tabsig.rs` `tabosc_apply`), and
     the slot holds at a tick start while off, so it becomes `x_phase` at once and the first tick on again starts
     from it;
   - in a sub-patch canvas, a message-driven `tabwrite~` (`SWITCH_TABWRITES`). Pd skips its perform while off, so its
     write phase holds and it writes nothing (libpd, a `phasor~ 220` into it, banged at load, at 70 ms while off and
     at 140 ms, read by a root `tabread~` swept at 10 Hz: the reader is not 64-periodic while off, the table keeps the
     points the last tick on wrote, peak 0.0999, and it changes again after the 140 ms bang), and a `bang` then only
     sets the phase to 0 (`tabwrite_tilde_start`, `src/d_array.c:242-252`), so the write starts at point 0 on the
     first tick on again. Its input is an exit of the gate keyed by the box (`build.rs`), and its per-sample step
     (`eval/tabsig.rs` `tabw_sample` / `tabw_sample_sel`) is taken only while the gate's flag is on (`abi.rs`): its
     phase holds, it stages nothing, and a tick end commits no new write; a command a bang leaves in its queue cell
     while off is applied by the first tick on at the latest, and the phase it sets does not move before;
   - in a sub-patch canvas, `catch~` (`SWITCH_CATCHES`). Pd's `throw~`s add into the `catch~`'s 64-sample bus
     whether or not the canvas runs (`sigthrow_perform`, `src/d_global.c:348-360`), and only the skipped
     `sigcatch_perform` (`:284-296`) outputs the bus and zeroes it, so the blocks thrown over an off span pile up and
     come out together on the first tick on again (libpd, a root `phasor~ 220` into a `throw~`: 0 while off, the first
     tick on again peaks at 2.7820 against 0.1 otherwise). pdlang keeps the bus in a 64-sample ring of the `catch~`'s
     own (`srp.tab_ring` with the `catch~` as writer and reader): the `catch~` reads the ring's point of the sample
     plus this sample's throws, added in Pd's order (the bus first, then the throws in the order they add, a throw
     that runs after the canvas as its previous block; `resolve.rs`). That sum is an input of the gate, so the
     throws' sources run whether or not the canvas is on, and the ring stores the gate's bus exit
     (`switch::CATCH_BUS_EXIT`): 0.0 while on (the canvas read the bus), the sum while off (`eval_gate`). A `throw~`
     of the `catch~`'s own canvas adds only while the canvas runs, and Pd's DSP order decides when the `catch~`
     reads it (libpd, an `osc~ 330` into it, the canvas on at load, off at 50 ms, on at 120 ms: created after the
     `catch~`, it is read in the same block and the first tick on again holds no old block; created before it, it is
     read in the next block, and the block it threw in the last tick on comes out in the first tick on again; with a
     root `phasor~ 220` `throw~` too, the first tick on again peaks at 2.7311). One read in the same block is left
     out of the bus the gate evaluates before its branch and its ring stores while off, and added, at its place in
     Pd's order, in the sum the `catch~` outputs inside the branch, from its input there (`switch::CATCH_RUN_ACC`,
     `resolve::switched_catch_sum`); one read in the next block is a previous-block read of the throw's gate exit
     (0.0 for a block the canvas was off), in both sums;
   - `line~` (`SWITCH_LINES`). Pd's `line~` takes its messages in the message call whether or not its canvas runs
     (`line_tilde_float`, `src/d_ctl.c:164-178`: a ramp time > 0 only stores the target and sets `x_retarget`, a time
     <= 0 jumps value and target at once; `line_tilde_stop`, `:180-184`, sets the target to the value), and only its
     perform, skipped while off, turns a pending retarget into a ramp of `nticks` ticks from the current value and
     advances it a tick (`line_tilde_perform`, `:92-123`): a ramp freezes while off, a target sent then starts its
     whole ramp at the first tick on again (libpd, `[0.8 500(` at load, off at 100 ms, on at 300 ms: 0.16 from 100 ms
     to the first tick on again, then the ramp goes on), and a jump or a `stop` sent while off sets the value the
     first tick on outputs. pdlang's `line~` keeps the same cells (the static schedule's, `rt.rs` `CtlRt::lines` /
     `line_pd`, or the queue's, `line_words`), written by its messages outside the gate; the block loop's per-sample
     step of each `line~` in a switched canvas (`CtlRt::line_gates`, from `switch::switched_line`) is a branch taken
     only while the canvas's flag cell is non-zero (`abi.rs` `gated_line`), so the cells stay as they are while off,
     and its output, which only the gate reads, is 0.0 then. Such a loop keeps the per-sample step (no `line~` run
     steps, `ln_run`): within a block loop's run the flag is constant, as the header alone delivers. In pdlang mode a
     host message can switch the canvas, or reach the `line~`, mid-tick, which Pd cannot: the step then starts or stops
     at that sample, as the gate does for the canvas's other kernels;
   - `vline~` (`SWITCH_LINES` too). Pd's `vline~` stores its segments in the message call, by logical time, whether
     or not its canvas runs (`vline_tilde_float`, `src/d_ctl.c:322-390`), and only its perform, skipped while off,
     reads them (`vline_tilde_perform`, `:246-307`): the value and slope freeze while off; the perform re-bases its
     block time on the logical time whenever that time is not the one it last ran at (`x_lastlogicaltime`, true at
     every tick), so the first tick on again takes each segment whose start passed while off and ends a ramp at its
     scheduled time (libpd, `[0.8 500(` at load, off at 100 ms, on at 300 ms: 0.1584 at 99 ms, 0.1616 at 301 ms, 0.32
     at 400 ms, 0.8 from 500 ms; `[0.6 200 50(` sent at 150 ms while off: 0.4515 at 301 ms, 0.6 at 400 ms). pdlang's
     `vline~` is on the run-time queue (`docs/DESIGN-vline.md`): its messages write its cells outside the gate, and its
     perform re-bases on the queue's tick time at every tick start already (`eval/vline.rs` `vline_sample_fn`), so the
     resynchronisation needs no state of its own; its per-sample call (`abi.rs`) is taken only while the canvas's flag
     is on (`CtlRt::line_gates`), the logical-time sum it reads in pdlang mode (`VL_SYS`) growing outside that branch;
   - in a sub-patch canvas, `delwrite~` with the `delread~`s of its line in the same canvas (`SWITCH_DELWRITES`), and
     a `delread~` of a line written outside every switched canvas (`SWITCH_DELREADS`). Pd skips `sigdelwrite_perform`
     (`src/d_delay.c:120-165`) and the canvas's `sigdelread_perform` (`:251-270`) while off: the line's write phase
     `c_phase` and its buffer hold, and the first tick on again reads on as if the off span had not been (libpd, `osc~
     440 -> delwrite~ 20`, `delread~ 5 -> outlet~`, off 100-300 ms: 0 while off, 0.0628 at 301 ms); a `delread~` of a
     root line has no state of its own and reads the line's current block when its canvas runs. pdlang's line is a
     per-sample ring with a write head and one read head per `delread~`, advanced together, so the store and the
     write head's step, and each of the line's reads and its head's step, are a branch taken only while the canvas's
     flag is on (`abi.rs`, `DelayRt::gates` from `switch::delay_gates`); a read gives 0.0 otherwise, which only the
     gate reads. A `delread~` of a root line is read every sample, before the gate, its head in step with the
     writer's. The writer's input is a gate of its own keyed by the writer, holding only that exit
     (`switch::delwrite_gate`): Pd's order needs the line written before the canvas's `delread~`s are read, and the
     canvas's other exits read them. So a node with state that feeds both the writer's input and another exit of the
     canvas would step in both branches: it is refused (`SWITCH_DELSHARE_REFUSAL`), a pure one (`SWITCH_PURE`,
     `SWITCH_MATHS`, a signal let) is not; and a writer in a canvas that also holds a `tabsend~` / `s~` / `send~` or a
     `catch~` (whose gate inputs are ring reads, `SWITCH_HOLDS`) is refused (`SWITCH_DELHOLD_REFUSAL`). A `delwrite~`
     is state for item 3;
   - in a sub-patch canvas, a C external's signal box (a block unit whose body is the external's `perform`,
     `unit/ext.rs`; `switch::switched_unit`): cyclone's `lores~` / `rampsmooth~`, ELSE's `vsaw~` / `white~`, ... Pd
     skips its perform while the canvas is off (`block_prolog`), so its state holds, and the canvas's `outlet~`s give
     zeros; a message into it is a call of the class's method, which Pd makes whether or not the canvas runs. Its
     signal inputs are the exits of one gate of the canvas keyed by the inlet (`switch::unit_gate`, `fanin_add_key(u,
     e, UNIT_IN_EXIT)`), holding only those inputs, so what feeds it inside the canvas steps only while the canvas is
     on; the canvas's flag rides past its inlets in the unit's inputs (a unit with no signal inlet, `white~`, has the
     flag alone), and the cut tick's first segment stores it in a tap of its own (`UnitInst::gate_tap`), whose last
     word the tick reads before the unit's `pdlang_ext_perform` call, taken only while it is non-zero
     (`unit.rs` `emit_tick_loop`); its output vectors then keep the last tick on's, which only the gates of the
     canvas's other exits read, as zeros. The flag is read once a tick, at the unit's call: a patch with a block unit
     delivers every message at a tick start in both pd modes (a host message in pdlang mode too: `sample-clock`,
     `docs/DESIGN-compat.md`), so the unit, its input gate and the gates reading it see one value all tick, Pd's tick
     rule. The unit's input gate is evaluated in the segment that feeds it and the gates reading its outputs in a
     later one, so a node of the canvas that feeds both the unit's inputs and another exit of the canvas (an
     `outlet~`, a writer, a `print~`, a signal -> control object, a `tabwrite~`, a `delwrite~`, another external's
     inputs) is refused, pure or not (`SWITCH_UNIT_SHARE_REFUSAL`, `switch::unit_shares`); a signal let (the parent's
     signal, evaluated before every gate) or another unit (read from its vectors) is not. An unswitched unit's IR is
     unchanged. The libpd renders (each canvas switched by host floats into `[r sw] -> [f]`, on, off, on): `phasor~
     110 -> lores~ 1000 0.5` with a `clear` sent while off, and an `inlet~ -> lop~ 50 -> rampsmooth~ 100 100` summed
     with the `inlet~` (pdlang-cyclone `p360a` / `p360b`), `vsaw~ 3 0.3` into an `outlet~` and a `lop~`, and a seeded
     `white~` (pdlang-else `pel_s_vsaw_switch*`): 0 while off, the first tick on again where the last tick on left it,
     exact and trace-exact in both pd modes. An external is state for item 3.
5. **Refused**, control layer first, each text naming `switch~`: reblocking arguments (a block size other than 0 / 64,
   an overlap other than 0 / 1, resampling, an offset, a symbol; `SWITCH_ARGS_REFUSAL`), except a sub-patch
   `switch~ N [O]` with `N` a power of two above 64, overlap 0, 1, 2 or 4 with a hop `N / O` of at least 64, no
   resampling and no offset, which is a region with on / off (`switch::region_switch_n`, `lower_region_switch`;
   `docs/DESIGN-block-unit.md` 9.3 SW2, SW3), and a sub-patch `switch~ N` with `N` a power of two below 64 (overlap
   0 / 1, no resampling, no offset), which is a gated canvas below one tick (`region::sub_tick_switch_n`; 9.3 SW1: the
   box becomes a `block~ N` beside a hidden flag that gates the canvas's exits, the canvas checked both as a switched
   one and as one below one tick): a root-canvas one, a period that is no power of two (`switch~ 192`, `switch~ 24`),
   an overlap above 4 (`switch~ 1024 8`), a hop below one tick (`switch~ 128 4`) and, below one tick, an overlap above
   1 (`switch~ 16 2`) keep `SWITCH_ARGS_REFUSAL`; such a region, and such a canvas below one tick whatever it holds,
   refuses a source that can send `bang`
   (`SWITCH_BANG_REFUSAL`, whatever the canvas holds; a receive only the host sends to is taken as a float source, and
   the run-time queue builds it no bang arm, so a host bang into it answers 0 at the call, `host-kind-refused`) and a `bang~` inside (`SWITCH_REGION_BANG_TILDE_REFUSAL`; below one
   tick `SWITCH_CLASS_REFUSAL`, as in a plain `switch~` canvas, and a `tabsend~` inside,
   `SWITCH_SUB_TICK_TABSEND_REFUSAL`); a `set`
   message box into it (`SWITCH_SET_REFUSAL`); two `block~` / `switch~` in one canvas (`SWITCH_TWO_REFUSAL`); a
   `switch~` canvas inside another where either reblocks, a region or a canvas below one tick
   (`SWITCH_NESTED_REFUSAL`), and a C external in a canvas nested in another switched canvas
   (`SWITCH_NESTED_CLASS_REFUSAL`, item 6); a `delread~`, `vd~` or `delread4~` outside a switched
   canvas of a line its `delwrite~` writes there (`SWITCH_DELREAD_OUT_REFUSAL`, on the reader: while off Pd holds the
   line's write phase, so a root `delread~ 5` repeats one 64-sample block of it, peak 0.099, which pdlang's delay line
   does not model; libpd, an `osc~ 440` line off 100-300 ms: every tick of the off span the same block), and a
   `delwrite~` on a switched root canvas (`SWITCH_DELWRITE_REFUSAL`); a reader inside a switched canvas of a writer
   of item 4, other than a `catch~`'s `throw~` of its own canvas, the innermost switched one around both
   (`SWITCH_READ_REFUSAL`: the writer's gate would be evaluated inside another gate's branch; checked over the whole
   canvas before any of it is resolved, `switch::check_reads`); a switched
   `tabsend~` into a table a control `tabread` reads (`SWITCH_CELLS_REFUSAL`); a node feeding both a switched C
   external's inputs and another exit of its canvas (`SWITCH_UNIT_SHARE_REFUSAL`, on that node); any other signal class inside a switched
   canvas (or its sub-canvases), and the sub-patch classes of item 4 in the root canvas, a C external included (`SWITCH_CLASS_REFUSAL`):
   every class not listed in item 4, whose lowering is not checked against the gate (`vd~` / `delread4~`,
   `vsnapshot~`, the vanilla block units `fft~` / `ifft~` / `rfft~` / `rifft~` / `framp~`, whose emitted bodies the
   perform gate does not cover, ...); a
   source that may bang a stateful canvas's `switch~` (`SWITCH_BANG_REFUSAL`). Control objects inside a switched
   canvas run as in Pd (switching affects DSP only).

   A `block~` that reblocks (the arguments `switch::args_ok` does not take) is checked by the same pass
   (`check_reblocking`, which calls `unit/region.rs`'s `check`) when its canvas or a canvas below it holds a signal object
   (a class name ending in `~` other than `block~` / `switch~` / `samplerate~`, a kept `inlet~` / `outlet~` included; a
   canvas whose owner chain the front end did not record counts as below). Pd delays such a canvas's output by N - 64
   samples (`block_prolog` / `block_epilog`, `vinlet_doprolog` / `voutlet_doepilog`); pdlang lowers it as a **region**
   (`docs/DESIGN-block-unit.md` 2.4, BT4) when the canvas is a sub-patch whose signal objects are `osc~` `phasor~`
   `noise~` `sig~` `*~` `+~` `-~` `/~` `max~` `min~` `sqrt~` `clip~` `expr~` (`$v` inlets), the transforms `fft~` `ifft~`
   `rfft~` `rifft~`, `framp~`, a `tabreceive~` over a table nothing writes at run time (it copies the first min(points, N)
   points a window), a `tabsend~` with the `tabreceive~` readers of its own canvas (BT5b2: it stores min(N, points) points a
   window, and a reader sorted before it sees the previous window's, after it the same window's) and its own `inlet~` /
   `outlet~`, N is a multiple of 64 and at least 64, the overlap is 1, 2 or 4 with a hop N / overlap of at
   least 64, and there is an `outlet~`. A transform in the canvas runs over the canvas's N points, as Pd's kernel does
   (`src/d_fft.c:102-141`, BT5a): the inner graph is cut around it into per-sample loops over the window with the
   N-point kernel between them, and a transform in a canvas whose N is not a power of two (Pd's "fft: blocksize (N) not
   a power of 2" error and zero output) is refused. The rest is refused,
   each text naming the `block~` and the cause: a root-canvas `block~`, a size that is not a multiple of 64 (32, 100),
   an overlap of 3 or 8, a hop below 64, resampling, an offset, a `set` or any message into the `block~`, two `block~` /
   `switch~` in one canvas, a reblocked canvas inside another, a float or message into an object of the canvas, a
   canvas without an `outlet~`, an `osc~` / `phasor~` where the overlap is above 1 (Pd's canvas then runs at overlap
   times the sample rate), a `tabreceive~` over a table a `tabsend~` of another canvas, a `tabwrite~` or a control
   `tabwrite` writes (a `tabsend~` read outside its own canvas), a receiver sorted before its sender in a canvas that holds
   a transform, and any other signal class (`BLOCK_REBLOCK_REFUSAL`, naming the lowest-numbered one: `tabwrite~` and
   `tabread4~` are two).
   Over control objects only, or with arguments that keep 64, it is lowered as before, and hvcc mode (which ignores
   `block~`) is untouched.
6. **A `switch~` canvas inside another**, neither reblocking, at any depth. Pd's DSP chain holds an inner canvas's
   prolog, code and epilog inside its parent's code (`ugen_done_graph`, `src/d_ugen.c:1276-1278`, `:1333-1334`),
   so the outer `block_prolog`'s jump while off (`:306-307`) skips the inner canvas whatever its own flag: it runs
   only while every switch around it is on, and its state holds otherwise (libpd, `[pd o]` holding `[pd i]`, each
   switched by its own inlet: a `phasor~ 77.7` of `[pd i]` gives zeros from the tick the inner switch went off to
   the tick both are on again, then 0.7700, its phase at the inner switch-off, though only the outer was off for
   the last 75 ticks; a `phasor~ 33.3` of `[pd o]` resumes at 0.6600, its phase at the outer switch-off). While the
   outer canvas runs and the inner is off, the inner's `outlet~` epilog gives zeros into the outer canvas, as for a
   canvas under the root. pdlang keeps the gate of item 2 per canvas and nests them (`switch.rs`):
   - every read of a box of a nested canvas from outside the outermost switched canvas around it enters through
     that canvas's gate (`outer_sub`): its exit for the box is the gate of the next canvas in, whose exit is the
     next one's, down to the box's own canvas (`gate_spec`, `nested_below`; a nested `delwrite~`'s gate of its own
     the same way, `delwrite_gate`). An inner `outlet~`'s gate is reached from its parent's nodes, so it sits in its
     parent's branch already. Each gate is thus evaluated inside its parent's branch, after its parent's inputs: a
     node of the outer canvas feeding the inner `inlet~` steps once a sample, only while the outer canvas is on;
   - a nested canvas's flag is the gate of its parent over its own `sig~` (`flag_signal`, keyed
     `catch_elem_key(flag, FLAG_AND_EXIT)`): its value while every canvas around is on, 0.0 otherwise. The kernel
     calls taken while a gate's flag is on (a `tabwrite~`'s step, `abi.rs`) read the innermost gate's flag
     (`exit_flag`), and the block loop's per-sample gates (a `line~` / `vline~` step, a delay line's write and
     reads) take a nested canvas's flag as on only while each flag around it is on (`switch_flag_on`, from the
     `CtlRt::line_gates` entries keyed by the flag node, `switch::nest_gates`). So a `line~` ramp, a filter's
     state, a `vline~` segment, a delay line's write phase and a `tabwrite~`'s phase all hold while any enclosing
     switch is off, and a message into them is still taken at once (libpd: a `lop~ 300` times a `line~` ramp in
     the inner canvas resumes where it stopped, a target sent while only the outer is off ramps from the first
     tick both are on);
   - a nested canvas holds every class of item 4 but the C externals: the per-sample ones, the filters, the table
     readers and `tabosc4~`, `line~` / `vline~`, `tabwrite~`, `delwrite~` / `delread~` (a `delwrite~` feeding a
     stateful node shared with another exit of any canvas around it keeps `SWITCH_DELSHARE_REFUSAL`, checked for
     each of them), and the classes whose gate exit is a ring, a bus or a reader's writer outside the canvas. Pd
     skips each one's perform while any switch around it is off (`block_prolog`, `src/d_ugen.c:301-321`), with the
     single-canvas rules of item 4 for what that leaves:
     - a `tabsend~` or `s~` / `send~` (`d_array.c` `tabsend_perform`, `d_global.c` `sigsend_perform`) leaves its
       table or buffer as its last tick under every switch on wrote it. Its exit in each gate around it is the next
       gate in, the innermost the writer's input, and its 64-sample ring is seeded at the sample start, before every
       gate, so each gate's value while off is the ring's point: a root reader repeats that block while either
       switch is off (libpd: a root `tabreceive~` and `r~` through the off spans of both switches, and while only
       the outer is off);
     - a `throw~` (`sigthrow_perform`, `d_global.c:348-360`) adds nothing while any switch around it is off: 0.0 in
       each gate;
     - a receive (`r~` / `receive~`, `tabreceive~`) reads nothing while off; the writer outside the outermost
       switched canvas it reads at its own sample is an input of each gate on the way, evaluated once, before the
       outermost gate's branch, so its sources run whether or not any canvas runs;
     - a `print~` posts no block, and a bang only sets its count, until the first tick every switch is on
       (`print_bang`, `d_misc.c:63-66`; libpd: bangs while only the inner, both, or only the outer switch is off
       post once at 401.333 ms, when both are on again); a `snapshot~` answers a bang with the value its last tick
       under every switch on stored; an `env~`'s sums and period count and a `threshold~`'s state and dead time
       freeze, and the first tick on again goes on. Each one's per-sample kernel call (`abi.rs`) takes the
       innermost gate's flag (`exit_flag`), on only while every flag around it is;
     - a `catch~` (`sigcatch_perform`, `d_global.c:284-296`) outputs and zeroes its bus only while every switch
       around it is on, so the blocks a root `throw~` throws while any of them is off pile up. Its bus with this
       sample's throws (`resolve::switched_catch_sum`) is an input of every gate around it, and its bus exit, the
       value its ring stores, is each outer gate's over the next gate in (`gate_spec`): the sum unless every canvas
       around it is on. A `throw~` adds in the `catch~`'s own block only when both have the same innermost switched
       canvas (`switch::own_throw`; then both run exactly while it runs); a switched `throw~` of another canvas, one
       around the `catch~`'s or nested in it included, is `SWITCH_READ_REFUSAL`.
     A C external's inputs are a gate of its one canvas and its `perform` call reads that canvas's flag in a segment of
     the tick of its own, which a nest of gates does not reach: it is refused there (`SWITCH_NESTED_CLASS_REFUSAL`).
     A region or a canvas below one tick nests with no `switch~` canvas (`SWITCH_NESTED_REFUSAL`). Each `switch~`'s
     sources keep item 3's rule (`SWITCH_BANG_REFUSAL`), the outer canvas's state counting the nested canvases'
     nodes.

Tests: the p155 probes vs libpd (rows of `tests/cases/vanobj.mk`), the classes of item 4 in a canvas switched on /
off / on / off / on vs libpd (`tests/cases/swclass.mk`, exact in both pd modes; `rsqrt~` / `q8_rsqrt~` / `exp~` have
no row there: libpd.a's -ffast-math kernels are a few ulps from pdlang's at the root too, 146 / 142 dB), the writers
and receives of item 4 the same way (`tests/cases/swsink.mk`: root readers created before and after the writer's
canvas, exact in both pd modes), `print~` (`sws_e_print`), `tabosc4~`, `tabwrite~` and `catch~` (the `swp_` rows, `catch~` also fed
by two root `throw~`s, one created before the canvas and one after: exact and trace-exact in both pd modes), `line~`
(a ramp, a target, a jump and a `stop` sent while off, on the static schedule and on the run-time queue) and a
`catch~` fed by a `throw~` of its own canvas (created after it and before it, and with a root `throw~` too) in
`tests/cases/swline.mk` (exact and trace-exact in both pd modes), `vline~` (a ramp, a delayed segment sent while
off, and on the run-time queue a ramp, a `stop`, a delayed segment and a jump sent while off) and the delay lines of
item 4 (a line and its `delread~` in the canvas, a feedback line fed through the canvas's `inlet~`, a root line read
in the canvas) in `tests/cases/swvline.mk` (exact and trace-exact in both pd modes), `snapshot~`, `env~` and
`threshold~` (each alone, a `snapshot~` beside an `env~` switched by queue messages, and switched by host floats) in
`tests/cases/swctl.mk` (exact and trace-exact in both pd modes), a canvas switched through a `pipe` in
`tests/cases/swext.mk`, the C externals of item 4 in the externals repositories' rows named there (exact and
trace-exact in both pd modes), the nests of item 6 in `tests/cases/swnest.mk` (two and three canvases deep, an inner
switch driven from its parent canvas and by host floats, an inner canvas off from load, and in the inner canvas a
`lop~` fed through both `inlet~`s, `line~` and `vline~` messages sent while one switch is off, a `delwrite~` with
its `delread~` and a `delread~` of a root line, a `tabwrite~` banged while one switch is off; exact and trace-exact
in both pd modes, where the gates of one canvas alone fail the last five), the classes of item 6's list in a
nested canvas in `tests/cases/swnsink.mk` (both canvases switched apart by host floats: a `tabsend~` and an `s~`
read by root readers created before and after the canvases, a `throw~` and a `send~` read at the root, a
`receive~`, an `r~` and a `tabreceive~` of root writers, a `print~` and a `snapshot~` banged while one or both
switches are off, an `env~` and a `threshold~` across the off spans, a `catch~` of root `throw~`s and of its own
canvas's, and three canvases deep; exact and trace-exact in both pd modes), the message-driven generators of item 4
in `tests/cases/swphs.mk` (a `phasor~` and an `osc~` given a phase and a frequency while off on the static schedule
and on the run-time queue, a phase from a loadbang inside the canvas, a `phasor~` in a nested canvas while only the
outer switch is off, a switched root canvas, a `tabosc4~` phase, a `noise~` `seed`, an `osc~` with phase messages
only, and a `phasor~` and an `osc~` in a canvas below one tick; exact and trace-exact in both pd modes), the unit tests `crates/pdlang-codegen/src/lower/switch_tests.rs` (a switched
external's `perform` counted per tick: on, off at the tick holding 10 ms, on at the tick holding 21 ms).

## 49. Vanilla Pd's reading `array` subcommands in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d `src/x_array.c`, the archive of `docs/TOOLCHAIN.md`, sha256 checked):

- `arrayobj_new` (`:842-874`) makes `array define` (also `array d`, or `array` with no symbol first), `array size`,
  `sum`, `get`, `set`, `quantile`, `random`, `max` or `min`; another subcommand is Pd's "array <x>: unknown function"
  (no object).
- `array define [-k] [-yrange lo hi] [-pix x y] NAME [SIZE]` (`:101-167`) declares a table of `(int) SIZE` points (100
  when absent or below 1, `table_donew`), zeros; `-k` keeps the contents Pd saves after the box. A bang outputs a
  pointer to it (`array_define_bang`); any other message is forwarded to the table (`array_define_anything`).
- The readers find the table by name (`array_client_getbuf`: a `garray` bound to the name: an `#X array`, a `table`
  or an `array define`). `array size NAME` (`:372-455`): a bang outputs the length; a float resizes the table. Its
  inlet 1 (a symbol inlet) re-targets the box.
- The range operations (`array_rangeop_new`, `:477-551`): creation args NAME, then the onset `x_onset` (0) and the count
  `x_n` (-1); inlet 0 a bang (or a float, which sets `x_onset` first), inlet 1 a float into `x_n`, inlet 2 the name.
  `array_rangeop_getrange` (`:553-593`): `onset = (int) x_onset` clamped to 0 .. n; `x_n < 0` -> the rest, else
  `(int) x_n` cut at the end. `array sum` (`:607-617`) adds the points in double and outputs a float; `array get`
  (`:638-650`) outputs them as a list; `array max` / `array min` (`:778-840`) start from -1e30 / 1e30 and index -1,
  keep the strictly greater (smaller) point and output the index (right outlet) before the value (left).
- libpd's `-O3 -ffast-math` x_array.o: `(int)` is `cvttss2si` (NaN and
  every value outside the int range give INT_MIN, so such an onset is 0 and such a count runs no point); the sum of
  more than 6 points is vectorised: two double lanes over groups of 4 (points 0 + 2 and 1 + 3 of a group), lane 1 +
  lane 0, then the remaining points in order (up to 6 points: in order from 0.0). max / min are scalar (`maxss` /
  `minss` with the index moved on a strict compare).

How pdlang lowers it (hvcc mode keeps its refusal: hvcc has no `array`):

1. **Route.** A libpd / pdlang-mode patch with an `array` box goes to the run-time queue on every control route
   (`ControlPlan::build_on_stack`, beside `value`), after each box's shape check (`pd_array_shape_refusal`,
   `pd_array_spec` in `crates/pdlang-control/src/control/prims.rs`); `build_queue` resolves every box on the patch before the queue
   expansion (`QSim::arr_spec`). A message into a signal object that the queue does not lower is refused with
   `PD_ARRAY_COUPLING_REFUSAL`.
2. **The table** is read as Pd holds it after the load (`pd_array_data`): exactly one `#X array` (Pd's size: `(int)
   SIZE`, 100 when <= 0; its `#A` values from point 0, the rest 0), `table NAME [SIZE]` or `array define NAME [SIZE]`
   of the patch, that nothing writes or addresses: a `tabwrite` / `tabwrite~` / `tabsend~` / `soundfiler` naming it, a
   message box naming it or a `send` to it refuses the box (a written table is the mutable queue table of
   section 50). The table is therefore a compile-time constant.
3. **Each result is a constant** (`QSim::pd_array_q`, qsim.rs). `array define`: a bang (its outlet is unconnected)
   does nothing. `array size`: a bang emits the length. A range operation with no run-time onset or count folds its
   result (`pd_array_range`, `pd_array_sum`, `pd_array_extreme`; `array get` emits the list). A float that may reach
   the onset (any source of inlet 0 other than a bang-only one: `loadbang`, `metro`, `bng`, `del`, a `trigger` `b`
   outlet, a `select` match, a `[bang(` box) or a message into the count inlet gives the box four queue cells
   (`x_onset`, `x_n`, two scratch cells): the dispatch stores the float, computes the clamped onset (0 .. len) and / or
   the count's class (len for `x_n < 0`, else `min((int) x_n, len)`, 0 for NaN and outside the int range) with
   `Floor` / `Min` / compares under `If`s, and reads the result from a constant table of the plan (`QueuePlan::tables`,
   lowered as a private constant global, not state): `len + 1` entries indexed by the onset or the count class, or
   `(len + 1)^2` for both (refused above 255 points). `max` / `min` read two tables (index, value) and emit outlet 1
   first.
4. **Refused**, control layer first, each text naming `array <subcommand>`: `array set` (`PD_ARRAY_SET_REFUSAL`),
   `quantile`, `random`, an unknown subcommand, a float into `array size` (a resize), `array define -k`, a connection
   from `array define`'s outlet (a pointer) or a message other than a bang into it, a connection into a reader's
   table-name inlet (a run-time re-target; a constant `symbol NAME` from a message box wired to it is built, section
   60), `-s` / `-f` struct fields, no table name, an extra argument (Pd's console
   warning), a missing or doubly named table, a written table, `array get` with a run-time onset or count (its list
   length would vary) or over an empty range, a message other than a bang / float into inlet 0 or a float into inlet 1
   (`PD_ARRAY_MSG_REFUSAL`), a box inside a signal sub-patch.
5. **Limits.** Pd adds the count and the onset in `int`; a count within `len` of 2^31 wraps there and reads past the
   table (undefined); pdlang reads to the end instead. A sum of points whose signed zeros differ only in sign follows
   the vector order modelled above; `maxss` / `minss` of +0 and -0 return the point as libpd does.

Tests: the p157 probes vs libpd (rows of `tests/cases/vanobj.mk`), the unit tests
`crates/pdlang-control/src/control/array_tests.rs`.

## 50. Tables written at run time by control objects in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d, the archive of `docs/TOOLCHAIN.md`, sha256 checked):

- `tabwrite NAME` (`src/d_array.c:913-967`): `tabwrite_new` (`:951-958`) sets `x_ft1 = 0` and adds the float inlet
  1 (`floatinlet_new`, `:956`). `tabwrite_float` (`:924-944`): `int n = x->x_ft1` (`:936`), `n < 0` -> 0, `n >=
  vecsize` -> `vecsize - 1`, then `vec[n].w_float = f` (`:941`). A list into inlet 0 goes through `obj_list`: element 1
  into inlet 1 first, then element 0 as the float (further elements find no inlet). `set NAME` re-targets the box
  (`tabwrite_set`, `:946-949`). A bang or another selector finds no method: Pd posts an error and writes nothing.
- `tabread NAME` (`:794-859`): `tabread_float` (`:804-821`): `int n = f` (`:816`), the same clamp to `0 .. npoints -
  1`, outputs `vec[n]` (0 when `npoints` is 0); a bang or another selector: no method, nothing out.
- `array set NAME [ONSET [N]]` (`src/x_array.c:670-683`, `array_set_list`): the range of `array_rangeop_getrange`
  (`:553-593`; section 49), `nitem` cut at the list length, each atom stored as `atom_getfloatarg` (a symbol is 0).
  `array size NAME` (`:417-423`, `array_size_bang`): a bang outputs the length; a float resizes (`:425-...`).
- libpd's `-O3 -ffast-math` d_array.o: both `int n = f` are
  `cvttss2si` (tabread_float `1c5c`, tabwrite_float `1f77`): NaN and every value outside the int range give INT_MIN,
  which the clamp makes 0 (so an index 1e10 or NaN reads / writes point 0, not the last point).

How pdlang lowers it (hvcc mode is unchanged: its static loadbang `__tabwrite`, hvcc's libs/pd/tabread.pd and its
refusals):

1. **Route.** A libpd / pdlang-mode patch with a control `tabwrite`, or with a control `tabread` in a patch that sends no
   list to a table's name (the loadbang `garray_list` fold keeps its route there), goes to the run-time queue
   (`ControlPlan::build`, `tabw_queue_plan`, `pd_sends_to_table` in `crates/pdlang-control/src/control/plan.rs`); hvcc's spliced `__tabread`
   is not used in the pd modes (`queue_tabread` in build_queue.rs returns false there).
2. **Storage** (`pd_mtab_init`, prims.rs; `QSim::mtab`, qsim.rs). Each table a control `tabwrite` / `array set` names
   is a run of queue cells holding Pd's load-time contents (`pd_array_data`: an `#X array` with its `#A` values, the
   rest 0; `table NAME [SIZE]` / `array define NAME [SIZE]` zeros, 100 points when SIZE is absent or below 1), listed in
   `QueuePlan::mtabs`. Cap: `PD_MTAB_MAX_LEN` = 65536 points (one state word each); a larger table is refused naming
   its size. Layout: `docs/STATE-ABI.md` "Tables written at run time".
3. **Statements** (queue.rs). `QE::PdIdx(len, x)`: Pd's `int n = f` (x86's `cvttss2si`, `x86_cvtt`) clamped to `0 ..
   len - 1`, as f32. `QE::CellAt(base, len, i)` reads point `i`; `QStmt::StoreAt { base, len, idx, v }` writes it. The
   IR (`queue_gen.rs`, `mtab_ptr`) clamps the index again (`fptosi.sat`, unsigned min with `len - 1`) so every input
   stays inside the run. Every pass that matches all variants handles them (range: `PdIdx` in `0 .. len - 1`, `CellAt`
   any float; t4: `CellAt` depends on the path, as a `StoreAt` earlier may have changed it).
4. **Writers.** `tabwrite`: one cell per box for `x_ft1` (0 at init); a float into inlet 1 stores it; a float into
   inlet 0 stores at `PdIdx(len, x_ft1)`; a list of two or more floats stores element 1 into `x_ft1` and then writes
   element 0; any other message lowers nothing (Pd's error). `array set` (`QSim::pd_array_set_q`): from the onset
   clamped to `0 .. len` (a creation onset folds; a connected onset inlet gives the box an `x_onset` cell), each atom
   while the point is inside the table, capped at a creation `N >= 0`.
5. **Readers.** A control `tabread` of a written table reads `CellAt(PdIdx(len, f))`. A control `tabread` of a READ-ONLY
   table reads Pd's contents (`pd_table_contents`) with the same index rule: a constant index folds; a run-time one
   reads `QueuePlan::tables` (a private constant global). An index of
   1e10 / NaN reads point 0, as Pd does. `array size NAME` (a bang) of a written
   table emits its length (a constant: the size never changes, a resize is refused).
6. **Refused**, control layer first, each text naming the box (`array sum` / `get` / `max` / `min` over a
   written table are built, section 51; `tabread~` / `tabread4~`, section 52; `tabosc4~` /
   `tabplay~`, section 53; `tabreceive~`, below); a second writer `tabwrite~` / `tabsend~` / `soundfiler` of a written
   table (`PD_MTAB_UNBUILT_READERS`; the control writer's own check in `pd_array_data` names it first: "`tabwrite~`
   (node N) may write it (a second writer, ..."), and a control `tabread` / `tabread4` over a table a `tabsend~` /
   `tabwrite~` writes (the same text: those tables are no queue cells); a float
   into `array size` (a resize); a `set` naming another table into `tabwrite` /
   `tabread` (`PD_TAB_SET_REFUSAL`; a constant `set` from a message box wired to the box's inlet 0 is
   built, section 57, and `PD_TAB_SET_REFUSAL` is left for one relayed any other way) and a connection into an `array`
   box's name inlet (a re-target; a constant `symbol NAME` from a message box is built, section 60); two tables of one
   name (the table-namespace check); a `tabwrite` with no name, a `$` / quoted name, an extra argument, a connection
   from it or into an inlet past 1; a written table that a message box or a `send` also addresses; a table above the
   cap.
7. **Limits.** A written table's size is fixed (no resize; a constant resize is built, section 56). A list into
   `tabwrite` with a symbol element stores it as 0 where Pd posts an error for the float inlet. A table only a
   loadbang list fills keeps the loadbang fold's contents for `tabread`.
8. **Canvas.** A writer's canvas does not matter, nor an `array` box's: a control `tabwrite` / `array set` (and
   every `array` subcommand) inside a sub-patch or an abstraction of a patch that has a signal sub-patch is built as
   at the root (`pd_mtab_add`, `pd_array_specs_rt` have no nesting test). Pd runs a control write at message time,
   between DSP ticks, wherever its box sits (`tabwrite_float` and `array_set_list` write the garray's points with no
   DSP-sort dependence), so a signal reader in any canvas sees the points the queue cells hold. A writer or reader in
   a `block~` / `switch~` canvas keeps its region's checks (a `tabread~` there under a `block~ 1024` is refused by
   the reblocking rule, docs/DESIGN-block-unit.md), and a second writer `PD_MTAB_UNBUILT_READERS` lists keeps its own
   refusal in any canvas. A `tabreceive~` over a written table is built at the root and in a reblocked canvas
   (`block~ N O`, the writer outside it or inside, a `bang~ -> until` writer there): Pd's `tabreceive_perform` copies
   the first `min(points, N)` of the table's current points at each run of its canvas, and the lowering reads the
   queue cells at the sample's place in the block (`pd_tabrecv`, `tabrecv_sample` over `mtab_buf`, eval/tabsig.rs),
   which change only between DSP ticks, zeros past the table's end; a table shorter or longer than the block, an
   `array set` writer. Rows `tests/cases/tabrecv.mk` (`ptr_*`, `exact` + `trace`, both pd modes); unit tests
   `lower/eval/tabrecv_ctl_tests.rs`. (A host message pdlang mode delivers inside a tick reaches the cells there, as
   for `tabread~`.) Rows: `tests/cases/nestwrite.mk` (`pnw_*`: a metro writer in a control-only sub-patch
   beside a signal sub-patch read there and by a root `tabread~`; a writer and its reader in an abstraction
   instanced twice over `$0` tables; a loadbang `until` fill in a signal abstraction read by `tabread4~` and
   `tabread~`; an `array set` in a signal sub-patch read by `tabread~`; a writer in a signal sub-patch read at the
   root), each `exact` + `trace` in both pd modes; unit tests `control/nestwrite_tests.rs`. The FFT corpus's qtfm1
   (brinkmann): its `abs_table1` and `abs_tanhdist1` writers are built (each in a wrapper vs libpd: inf dB, traces
   line-exact, both pd modes); `abs_monoblur4096`'s `tabreceive~` over `$0-spectsum` (which its own `bang~ ->
   until` loop `tabwrite` writes) is built, and its next table blocker is the control `tabread $0-spect` of that loop
   over the table its `tabsend~` writes (docs/DESIGN-block-unit.md names it and the ones after it).

Tests: the p158 probes vs libpd (rows of `tests/cases/vanobj.mk`), the unit tests
`crates/pdlang-control/src/control/mtab_tests.rs`.

## 51. `array sum` / `get` / `max` / `min` over a table written at run time in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d `src/x_array.c`, the archive of `docs/TOOLCHAIN.md`): the range operations read
the table's CURRENT points each time they run (`array_rangeop_getrange`, `:553-593`, then `array_sum_bang` `:607-617`,
`array_get_bang` `:638-650`, `array_max_bang` / `array_min_bang` `:778-840`); the onset / count rules are section 49's.
libpd's `-O3 -ffast-math` x_array.o (its three functions
are instruction-identical to the ones section 49 read): `array_sum_bang` takes 1 .. 6 points in order
from 0.0 (`1823`-`18a2`: one `cvtss2sd` + `addsd` per point); more points run gcc's vector loop (`1607`-`1801`:
`cvtps2pd` of points 0-1 and 2-3 of each group of 4, `addpd` of the two, then into the two-lane accumulator; the first
group of a group count that is 3 mod 4 is taken as it is (`1636`, no add to 0.0), every other start adds to a `pxor`
0.0), then `unpckhpd` + `addpd` (lane 1 + lane 0, `180a`-`1810`) and the 0-3 points left in order; `cvtsd2ss` at the
end. A count of 0 outputs +0.0 (`1919`). `array_max_bang` / `array_min_bang`: `comiss` + `cmova` (the index moves only
on a strictly greater / smaller point, so the first of equal points wins) and `maxss` / `minss` for the value.

How pdlang lowers it (hvcc mode is unchanged: hvcc has no `array`):

1. **Which tables.** A range operation names a table that a control `tabwrite` / `array set` writes (section 50,
   `pd_ctl_writer_table`; `pd_array_data` accepts it for every `array` box) -> `QSim::pd_array_cells_q` (qsim.rs),
   after `pd_array_q`'s message handling (a float into inlet 0 / 1 stored in the box's `x_onset` / `x_n` cells as in
   section 49). A table nothing writes keeps section 49's constant results (no loop, no cells).
2. **The range.** Creation onset and count fold (`pd_array_range`). A run-time onset or count is clamped into the
   box's scratch cells exactly as in section 49 (`pd_array_index`: the onset to `0 .. len`, the count's class `len`
   for `x_n < 0`, else `(int) x_n` cut at `len`, 0 for NaN / outside the int range); the count is then
   `min(class, len - onset)` (`QE::Bin(Min)` / `Sub`). No constant result table is built, so section 49's cap of 255
   points for a run-time count does not apply to a written table.
3. **The loop.** `QE::CellRange(op, base, len, o, k)` (queue.rs; `CellOp::Sum`, `Max` / `MaxAt`, `Min` / `MinAt`)
   reads the `k` cells from `base + o`. Reference machine: `cell_range_value` = `pd_array_sum` / `pd_array_extreme`
   over the cells. IR (`cell_range` in `crates/pdlang-codegen/src/lower/queue_gen.rs`): `o`, `k` converted (`fptosi.sat`) and clamped
   again (`0 .. len`, `0 .. len - o`) so every load stays inside the table's run; `Sum`: `k <= 6` -> the in-order loop
   from 0.0; else the group loop over `g = k >> 2` groups with two f64 phis (lane 0 `+= x0 + x2`, lane 1 `+= x1 + x3`,
   both from -0.0 when `g & 3 == 3`, else 0.0), `lane1 + lane0`, the in-order loop over points `4g .. k`, `fptrunc`.
   `Max` / `Min`: from -1e30 / 1e30 and index -1, `better = v > best` (`<`) moves the index to `o + i`, `best = best >
   v ? best : v` (`<`). No fast-math flag (C4). Every pass that matches all `QE` variants handles it: range.rs (`MaxAt`
   / `MinAt` in `-1 .. len - 1`, else any float), t4.rs (path-dependent, as `CellAt`), build_queue.rs (`map_qv`).
   Over a table a host-loaded `soundfiler read -resize` sizes, whose length is a run-time value (its length cell),
   `QE::CellRangeL(op, base, n, o, k)` is the same loop with the clamps against the value `n`; `QE::CellAtL` and
   `QE::Cell4L` are the control `tabread` / `tabread4` there (DESIGN-soundfiler.md section 9, "Step 3b result").
4. **Outputs.** `sum`: one float. `max` / `min`: both loops run (index and value) before anything is emitted, then
   outlet 1 (the index) and outlet 0 (the value), so a writer downstream of the index outlet cannot change the value
   Pd already computed. `get` (a creation range only): one `QE::CellAt` per point, the list emitted.
5. **Caps.** `array get` over a written table lists at most `PD_ARRAY_RANGE_MAX_LEN` (255) points; a longer range is
   refused naming the table and the count (control layer, `pd_array_spec`). The loops have no cap beyond the table's
   (`PD_MTAB_MAX_LEN`, section 50).
6. **Still refused**, control layer first: `array get` with a run-time onset or count (its list length varies);
   `tabreceive~` / `tabwrite~` / `tabsend~` / `soundfiler` and control `tabread4` over a
   written table (section 50, `PD_MTAB_UNBUILT_READERS`; `tabread~` / `tabread4~` are built, section
   52, `tabosc4~` / `tabplay~`, section 53); a float into
   `array size` (a resize); `set` into `tabwrite` / `tabread` naming another table (built from a
   message box wired to inlet 0, section 57) and a connection into an `array`
   box's name inlet (re-targets; a constant `symbol NAME` from a message box is built, section 60); `array quantile` /
   `random`.
7. **Limits.** In the unrolled iterations of libpd's `array_max_bang` / `array_min_bang` gcc swaps `maxss` / `minss`'s
   operands for some points (`max.dis` `2c59`: `maxss %xmm1,%xmm8`), which differs from `best > v ? best : v` only
   for a NaN point or a +0 / -0 tie; pdlang follows section 49's model there (as for read-only tables). A -0 sum
   cannot be seen at `dac~` (the output adds the signal to 0.0); the unit tests check it on the reference machine.

Tests: the p159 probes vs libpd (rows of `tests/cases/vanobj.mk`), the unit tests
`crates/pdlang-control/src/control/mtabrange_tests.rs`.

## 52. `tabread~` / `tabread4~` over a table written at run time in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d, the archive of `docs/TOOLCHAIN.md`, sha256 checked):

- `tabread~ NAME` (`src/d_array.c:423-509`): `tabread_tilde_perform` (`:441-467`) looks the table up each DSP tick
  (`dsparray_get_array`, `:449`) and reads `buf[index].w_float` (`:465`) with `int index = *in` clamped to `0 ..
  maxindex` (`:459-464`): it reads the table's CURRENT points, whatever wrote them. `tabread4~ NAME`
  (`:511-622`, `tabread4_tilde_perform` `:530-577`) the same, with the 4-point rule of eval/tabsig.rs's header.
- A control `tabwrite` stores `vec[n].w_float = f` at once (`:924-944`, `:941`); `array set` likewise (x_array.c
  `array_set_list`, section 50).
- Order (`src/m_sched.c:365-390`, `sched_tick`): every clock due before the next tick's time runs, then
  `dsp_tick()`. So a write by a message (metro, delay, loadbang, host message) is seen by the readers from the next DSP
  tick on; in pdlang mode a host message at an offset is delivered at that sample.

How pdlang lowers it (hvcc mode is unchanged: hvcc's walk refuses the class there):

1. **Which tables.** The queue plan's `QueuePlan::mtabs` (section 50): a table a control `tabwrite` / `array set` writes.
   `PD_MTAB_UNBUILT_READERS` (prims.rs) does not hold `tabread~` / `tabread4~`. In lower, `resolve.rs` passes the
   plan's `mtabs` to `tabsig::pd_table_w`; for a table in it `mtab_table` checks with `writer_of(.., ctl = true)` (the
   control `tabwrite` / `array` boxes naming it are the queue's; any other writer keeps the read-only reader's refusal) and takes
   the load-time contents from `pd_mtab_init` (their length must equal the cells'). Reader shapes (one name, no message
   into an inlet, inlets in range) are the read-only reader's checks.
2. **The read.** `Signal::TabRead` (eval.rs) passes `tabsig::mtab_buf` as `tabsig_sample`'s `buf`: the queue word of the
   table's first point (`QueueRt::mtab_words`, `lay.cells + first`), so the kernel indexes the cells instead of the
   constant global. The index rules (`cvttss2si` / `cvttsd2si`, both clamps, the f32 split for a constant 0
   onset) are the read-only reader's. `eval_node` takes the queue (`qrt`) for this; no other variant reads it.
3. **Timing.** The per-sample loop reads the cells after the sample's deliveries (as the queue's `sig~` cells,
   abi.rs); the block loop delivers at run starts and reads them in the run. A write by a message is therefore
   seen from the sample of its delivery: libpd mode delivers at tick starts (Pd's `sched_tick` order), pdlang mode a
   host message at its offset. The unit tests compare the JIT with `tabsig_ref` on the reference machine's cells
   (`QueuePlan::run_cell`) sample by sample; the p160 probes compare with libpd.
4. **Layout and IR.** No new cell (docs/STATE-ABI.md "Tables written at run time"); a patch with no control-written
   table keeps its IR (release irdiff identical on every other default row in all three modes). No fast-math flag (C4).
5. **Still refused**, control layer first (`tabosc4~` / `tabplay~` over a written table are built, section
   53): `tabreceive~` / `tabsend~` / control `tabread4` (the class check); a second
   writer, `tabwrite~` / `soundfiler` / a message or `send` to the table (`pd_array_data`: "a second writer ... is not
   built yet"); a float into `array size`; a float into the reader (the queue's message-into-a-signal-object refusal,
   plan.rs; a constant `set NAME` into the reader is built, section 58) or a `set` into `tabwrite` naming
   another table (`PD_TAB_SET_REFUSAL`; built from a message box wired
   to the `tabwrite`'s inlet 0, section 57).
6. **Limits.** A table a control `tabwrite` names but the queue simulation never reaches is not in `mtabs`: its signal
   reader keeps the read-only reader's refusal (`` `tabwrite` writes it ``). The plan.rs text for a `set` into the reader
   names a `value` box (the queue-coupling text section 50 reuses).

Tests: the p160 probes vs libpd (rows of `tests/cases/vanobj.mk`), the unit tests
`crates/pdlang-codegen/src/lower/eval/mtabsig_tests.rs`.

## 53. `tabosc4~` / `tabplay~` over a table written at run time in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d, sha256 checked as section 52):

- `tabosc4~ NAME` (`src/d_osc.c`): `tabosc4_tilde_dsp` (`:540-547`) calls `tabosc4_tilde_set` (`:504-538`), which takes
  the array's vector `x_vec` and posts an error and keeps no vector unless the table has 2^k + 3 points (`:521-523`);
  `tabosc4_tilde_perform` (`:452-502`) reads `addr[0..3].w_float` from `x_vec` (`:478-481`) every sample, so it reads
  the table's CURRENT points. Phase and frequency rules are eval/tabsig.rs's.
- `tabplay~ NAME` (`src/d_array.c`): `tabplay_tilde_perform` (`:313-353`) looks the array up each DSP tick
  (`dsparray_get_array`, `:320`) and copies `(wp++)->w_float` (`:331`): the CURRENT points. `tabplay_tilde_list`
  (`:374-387`) / `stop` (`:389-394`) and the done clock are the read-only `tabplay~`'s.
- A control `tabwrite` / `array set` writes the points at once and `sched_tick` runs a tick's messages before its DSP
  (section 52), so both readers see a write from the next DSP tick on; in pdlang mode a host message at an offset
  from that offset (the queue's delivery).

How pdlang lowers it (hvcc mode is unchanged: hvcc's walk refuses the classes there):

1. **Which tables.** `PD_MTAB_UNBUILT_READERS` (prims.rs) does not hold `tabosc4~` / `tabplay~`. `tabsig::pd_tabosc` /
   `pd_tabplay` take the queue plan's `mtabs` as `pd_table_w` does: a table in it goes to `mtab_table` (the queue's own
   control boxes skipped, the load-time contents from `pd_mtab_init`). Their callers pass the plan's `mtabs`
   (`resolve.rs`; `build.rs`'s done-connected `tabplay_signal`). The `tabosc4~` phase-inlet check in `build.rs` runs
   before the queue plan exists: it passes `tabsig::pre_queue_mtabs` (the written tables as `pd_mtab_init` finds them;
   empty when `pd_mtab_init` refuses, so its refusal and the reader's keep section 52's order).
2. **The read.** `Signal::TabOsc` / `Signal::TabPlay` (eval.rs) pass `tabsig::mtab_buf` as the kernel's `buf` when no
   `tabwrite~` slot writes the table (`t.slot` is None): the kernels index the cells (one f32 word per point) instead
   of the constant global, with Pd's interpolation, phase and play rules unchanged. A written table whose size
   `tabosc4~` rejects keeps the read-only reader's zeros (as a read-only one of that size; Pd posts its error).
3. **Timing.** As section 52: the cells are read after the sample's deliveries. The unit tests
   (`crates/pdlang-codegen/src/lower/eval/mtabosc_tests.rs`) check that the reference machine's contents are constant inside each
   tick and compare the JIT with `tabosc_ref_tick` / tabplay's `ref_tick` on each tick's contents; the p161 probes
   compare with libpd (a write in the same tick as a `tabplay~` start, a host `[r]`, the done outlet re-starting).
4. **Layout and IR.** No new cell, no layout change (docs/STATE-ABI.md unchanged); a patch with no control-written
   table keeps its IR (release irdiff identical on every default row but the new p161 probes in all three modes). No
   fast-math flag (C4). No `crates/pdlang-control/src/control/build_queue.rs` change.
5. **Still refused**, control layer first: `tabreceive~` / `tabsend~` / control `tabread4` (the class check; a control
   `tabread4` over a written table is the next step); a second writer `tabwrite~` / `soundfiler` / a message or `send`
   to the table; a float into `array size`; a `set` into `tabosc4~` (plan.rs's queue-coupling text, which names a
   `value`, as section 52's 6) or into `tabplay~` (`PD_TABPLAY_SET_REFUSAL`) stay refused (a `set` into
   `tabread~` / `tabread4~` is built, section 58), or into `tabwrite` naming another table
   (`PD_TAB_SET_REFUSAL`; built from a message box wired to its inlet 0, section 57). The
   `PD_MTAB_UNBUILT_READERS` text lists `tabreceive~`, a control `tabread4` and the second
   writers.

Tests: the p161 probes vs libpd (rows of `tests/cases/vanobj.mk`) and the unit tests.

## 54. The control `tabread4` in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d, the archive of `docs/TOOLCHAIN.md`, sha256 checked):

- `tabread4 NAME` (`src/d_array.c:845-912`) has one inlet and one float outlet; a float runs `tabread4_float`
  (`:855-889`), a list its first float (`obj_list`), `set NAME` re-targets the box (`:891-894`). It has no onset inlet.
- `tabread4_float`: a table of fewer than 4 points outputs 0; `f <= 1` outputs point 1; `f >= npoints - 2` (the int
  converted to float) outputs point `npoints - 2`; else `n = (int)f`, `frac = f - n`, `a b c d` = points `n - 1 .. n +
  2` and `b + frac * (cminusb - 0.1666667f * (1.-frac) * ((d - a - 3.0f * cminusb) * frac + (d + 2.0f*a -
  3.0f*b)))`, rounded to float by `outlet_float`. The `1.` literal makes the outer part double.
- The reference is the `-ffast-math` libpd.a (`tabread4_float`; constants `.LC5`
  1.0f, `.LC6` 3.0f, `.LC12` 1.0, `.LC13` (double)0.1666667f). Its order: in float, `t = (((a - d) + cminusb * 3) * frac -
  (a + a)) + (b * 3 - d)` (the C's minus moved inside the bracket); in double, `w = (1 - frac) * 0.1666667f` and
  `((t * w + cminusb) * frac + b)`. Both compares are `comiss` with `jae`: NaN fails both and reaches the formula with
  `n = INT_MIN` (Pd then reads outside the array; not modelled: pdlang clamps `n` to `1 .. npoints - 3`, a no-op for
  every other float, and outputs NaN).
- It reads the table's CURRENT points (`garray_getfloatwords` on each float), so a control `tabwrite` / `array set`
  earlier in the same tick is seen at once (section 50).

How pdlang lowers it (hvcc mode is unchanged: hvcc has no control `tabread4`, and its refusal texts are kept):

1. **Route.** A libpd / pdlang-mode patch with a control `tabread4` goes to the run-time queue (`plan.rs`, beside
   section 50's `tabwrite` / `tabread` rule); `check_lowered_classes` lets the class through in the pd modes
   (`classes.rs`); `QSim::pd_tab_q` (`qsim.rs`) takes it with `tabread`'s message rules (inlet 0, a float or a list's
   first float, a `set` of its own table a no-op, another table refused (a constant one from a message box
   wired to its inlet 0 re-targets it, section 57), any other message nothing).
2. **The read.** Over a table a control object writes at run time (`mtab_init`): `QE::Cell4(base, len, f)` on the
   table's cells. Over a read-only table: a constant float folds at build time (`pd_tabread4`), a run-time one is
   `QE::PdTab4(t, f)` on the plan's constant table (`QueuePlan::tables`, as `tabread`'s `QE::TabRead`). A table of
   fewer than 4 points outputs the constant 0. `PD_MTAB_UNBUILT_READERS` (prims.rs) does not list it, and its
   refusal text does not name it.
3. **IR.** `queue_gen.rs` `tab4`: branch-free, `pd_tabread4`'s operations in its order with no fast-math flag (C4): the
   two ordered compares select point 1 / point `len - 2`; `x86_cvtt` then the clamp keeps every load inside the
   table. The reference machine (`queue.rs`) calls `pd_tabread4`; `range.rs` gives the value `Iv::TOP`; `t4.rs`
   treats `Cell4` as path-dependent (as `CellAt`).
4. **Layout.** No new cell (a read-only table is a constant global, a written one is section 50's cells); a patch with
   no control `tabread4` keeps its IR (hvcc-mode release irdiff identical on every default row).
5. **A NaN index**: Pd reads `vec[INT_MIN]` (outside the array: undefined behaviour, no defined
   output to match); pdlang clamps the point into the table and outputs NaN (`frac` is NaN). This is a deliberate
   deviation where Pd has no defined result, not a parity claim.

Tests: the p162 probes vs libpd (rows of `tests/cases/vanobj.mk`), the unit tests
`crates/pdlang-control/src/control/ctltr4_tests.rs`.

## 55. `array quantile` / `array random` in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d `src/x_array.c`; the `-ffast-math` libpd.a's x_array.o
keeps the C's order):

- `array quantile NAME [ONSET [COUNT]]` (`array_rangeop_new` with an onset and a count inlet, `:687-695`): inlet 0 a
  float f, inlet 1 the onset `x_onset`, inlet 2 the count `x_n`, inlet 3 the name; one float outlet. No bang method
  (a bang posts "no method for 'bang'").
- `array_quantile_float` (`:697-715`): `array_rangeop_getrange`'s range (section 49); the double sum of the points
  `> 0` (a NaN point is not), `sum *= f`; then for `i` in `0 .. nitem - 1` a point `> 0` is subtracted and the walk
  stops at the first `sum < 0` (a NaN sum never stops it); the output is `i`, relative to the onset (`nitem - 1` when
  the walk does not stop, 0 for `nitem <= 1`). The libpd.a build sums in order (8-way unrolled, no reassociation).
- `array random NAME [ONSET [COUNT]]` (`:717-756`): no onset inlet (a float into inlet 0 sets `x_onset`, then draws),
  inlet 1 the count, inlet 2 the name. Its own `static unsigned int random_nextseed = 584926371`, stepped `* 435898247
  + 938284287` per `array random` created (no mask; NOT shared with `random`'s `makeseed`, `crates/pdlang-control/src/control/pdrandom.rs`); `x_state` is
  that value. A bang: `x_state = x_state * 472940017 + 832416023`, then the quantile at `(1./4294967296.0) * (double)
  x_state` passed as a `t_floatarg` (`cvtsd2ss`: rounded to f32, 1.0 for a state near 2^32). `seed f` sets
  `x_state` through a 64-bit `cvttss2si` (low 32 bits kept, as `random`'s seed).
- A list into inlet 0 (`obj_list`): element j into inlet j first (onset / count), then element 0 as the float. An
  element into the name inlet makes Pd post "inlet: expected 'symbol' but got 'float'".

How pdlang lowers them (hvcc mode keeps the class refused):

1. **Shape.** `pd_array_spec` (prims.rs) takes both subcommands (`PdArrayOp::Quantile` / `Random`, `is_walk`):
   quantile has 4 inlets, random 3. The onset / count are run-time (`pd_array_onset_dyn` / `pd_array_count_dyn`)
   when a float may reach their inlet, or a list inlet 0 (a non-bang source into inlet 0). A read-only table over
   `PD_MTAB_MAX_LEN` points is refused (its copy is cells).
2. **The table.** Both walk cells: a run-time-written table's (`QSim::mtab`, section 50), else a copy of the
   read-only table made the first time a walk reaches it (`QSim::arr_copy`; not a `QueuePlan::mtabs` entry, so the
   signal readers and `tabread` keep their constant table).
3. **Messages** (`QSim::pd_array_walk_q`): quantile: a float into inlet 0 walks at it; a float into inlet 1 / 2 stores
   the onset / count cell (the range operations' four cells, section 49); a bang does nothing (Pd only posts; as the
   control `tabread`'s). random: a bang draws (`QE::PdArrRand` on the box's `x_state` cell, which starts at
   `pd_array_random_init_state(rank)`, rank = the box's position among the patch's `array random` boxes in Pd's
   creation order, `pd_array_random_boxes`), then walks at the draw; a float stores the onset and draws; a constant
   `seed f` is a `SetBits` (`pd_random_seed_of`), a run-time one is refused (`QUEUE_VALUE_REFUSAL`); a float into
   inlet 1 stores the count. A list of floats into inlet 0 follows `obj_list` (an element into the name inlet is
   dropped: Pd's console error is not modelled). Anything else is refused (`PD_ARRAY_WALK_MSG_REFUSAL`).
4. **The walk.** `QE::CellQuant(base, len, o, k, f)`, `o` / `k` from `pd_array_range_q` (the range operations' clamp,
   shared with `pd_array_cells_q`). Reference machine (`queue.rs`): `pd_array_quantile`. IR (`queue_gen.rs`
   `cell_quant`): two loops, the f64 sum of the points `> 0` (`fcmp ogt`, so NaN is skipped), `* (double) f`, then the
   walk with an ordered `< 0` exit; no fast-math flag (C4). `QE::PdArrRand`: the i32 multiply-add, `uitofp` to
   double, `* 2^-32`, `fptrunc` to f32. `range.rs`: the index is in `0 .. len - 1`, the draw in `[0, 1]`; `t4.rs` /
   `bounds.rs` treat `PdArrRand` as a non-Store write of its cell (as `PdRand`) and `CellQuant` as path-dependent.
5. **Layout.** New cells only for a patch with one of these boxes (the four range cells, one state cell per `array
   random`, a read-only table's copy); every other patch keeps its IR (hvcc-mode release irdiff identical).

Tests: the p163 probes vs libpd (rows of `tests/cases/vanobj.mk`), the unit tests
`crates/pdlang-control/src/control/arrq_tests.rs`.

## 56. `array size` with a float resizes its table in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d):

- `array_size_float` (`src/x_array.c:425`): for a named table (`array size NAME`; the `-s` struct-pointer form is
  refused, section 49) it finds the `garray` and calls `garray_resize_long(y, f)`. A `#X array`, a `table` and an
  `array define` are all garrays.
- `garray_resize_long` (`src/g_array.c:1327`): `n = (long) f` (x86-64 `cvttss2si`: truncation toward zero), `n < 1`
  -> 1; the same size returns; else `array_resize_and_redraw` -> `array_resize` (`:65`): `resizebytes`, then
  `word_initvec` zeroes only the points from the old length up. The old points are kept; points a shrink drops come
  back as 0 when the table grows again. A table used in DSP (`x_usedindsp`) calls `canvas_update_dsp`.

How pdlang lowers it (hvcc mode keeps the class refused):

1. **The rule.** A table is resized at run time when an `array size NAME` box has a connection into inlet 0 from a
   source that may send more than a bang (`pd_resizer_table`, prims.rs). Every such source must be a message box of one
   finite number (`pd_const_msg_float`); the table then takes one of a finite set of lengths: its load length and each
   constant's `pd_resize_len` (the truncation, at least 1). `pd_resize_lens` returns them per table (`PdResize`).
2. **Capacity and cells.** The table is a run-time table (`pd_mtab_init` lists it, section 50) whose cells hold its
   capacity, the largest of those lengths (the points past the load length start at 0); `QueuePlan::mtabs` records
   the capacity. One more cell after them holds the current length (`QSim::mtab_lc`), its load length at start.
3. **A resize** (`QSim::pd_resize_q`): the length cell takes the new length and the cells from it to the capacity are
   stored 0 (constant-index `StoreAt`s, `capacity - n` of them). Every writer is cut at the current length, so the
   cells past it stay 0, and a later grow finds the zeros `word_initvec` writes. Resizing to the same size changes
   nothing, as Pd's early return.
4. **Readers and writers** (`QSim::pd_by_len`): a control `tabread` / `tabread4` / `tabwrite` (`pd_tab_q`) and every
   `array` box but `define` / `size` (`pd_array_q`: `sum`, `get`, `max`, `min`, `set`, `quantile`, `random`) over a
   resized table are generated once per length it can take, each under a `QCond::BitsEq` branch on the length cell,
   with `QSim::mtab` giving that length: the existing lowering (sections 50, 51, 54, 55) runs unchanged at a constant
   length, so no queue IR, reference-machine or range-analysis change was needed. A reader's output is generated in
   each branch (statement count times the number of lengths, under `MAX_QUEUE_FLAT_STMTS`). A shared proc (pass 2)
   never inherits a caller's branch length. An `array size` bang outputs the length cell.
5. **Refused**, each with its own text: a resize value that may not be a finite constant (`PD_ARRAY_RESIZE_REFUSAL`,
   e.g. a `[r]` or a `$1` into the size inlet, or a message box of two atoms); a capacity above `PD_MTAB_MAX_LEN`
   ("resizing table `T` to N points (more than the 65536 ..."); a `tabplay~`, `tabwrite~`, `tabreceive~` or
   `tabsend~` over a resized table (`PD_RESIZE_SIG_CLASSES`, each with its own reason; `tabread~`, `tabread4~` and
   `tabosc4~` are built, section 61, which also lists `tabosc4~`'s own refusals); an `array get` whose range is
   empty, or over 255 points, at one of the lengths the table can take.
6. **Layout.** New cells only for a patch that resizes a table; hvcc-mode release irdiff identical, and in libpd /
   pdlang mode only the new p166 probes differ (refused before the change).

Probes (the p166 rows of the compliance suite, `tests/cases/vanobj.mk`): grow, shrink then grow, a size
below 1, fractions, the same size twice, `array size` bangs, `tabread` / `tabread4` / `array sum` / `get` / `max` /
`min` past the old end, `tabwrite` / `array set` cut at the length, an `#X array`, a `table`, an `array define`,
resizes from a loadbang, a metro and host `[r pin]` / `[r pinb]`.

## 57. A constant `set` re-targets a control `tabread` / `tabread4` / `tabwrite` in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d `src/d_array.c`):

- `tabread_set` (`:823`), `tabread4_set` (`:891`) and `tabwrite_set` (`:946`) only store the new name (`set` takes one
  `A_SYMBOL`); `tabread_float` (`:804`), `tabread4_float` (`:855`) and `tabwrite_float` (`:924`) look the table up by
  that name on every float (`pd_findbyclass`). With no table of that name they post `"%s: no such array"` and output /
  write nothing. A `set` with no argument or a float argument is a "bad arguments" error. `tabwrite`'s float inlet 1
  (`x_ft1`) does not depend on the table.

How pdlang lowers it (hvcc mode is unchanged):

1. **Candidates** (`pd_tab_set_names`, prims.rs): a box's tables are its own (first) and, in order, every other table
   a `set NAME` names in a message box wired to its inlet 0 (each local message of the box, `split_msg`; a `set NAME,
   F` box counts). The patch is checked when the queue's tables are resolved (`pd_mtab_init`), so a refusal does not
   depend on whether the `set` is reached.
2. **Cell and dispatch** (`QSim::pd_tab_sel`, `pd_tab_q`): a box with more than one table gets a cell holding the index
   of its current table (0, its own, at creation). A `set NAME` into inlet 0 stores NAME's index (`QSim::pd_tab_set`);
   a float or list into inlet 0 loads the cell and runs the existing lowering (sections 50, 54) once per table, each
   under a `QCond::BitsEq` branch (as section 56's length dispatch, which still runs inside each branch). A float into
   `tabwrite`'s inlet 1 stores `x_ft1` with no dispatch. A box with one table has no cell: a `set` of its own table is
   a no-op, as before.
3. **Writes** (`pd_ctl_writes`): every table a re-targeted `tabwrite` can write is a run-time table (`pd_mtab_init`
   lists it, section 50), so its other readers (`tabread`, `tabread4`, the `array` subcommands) read the cells the
   writes land in. A message box of `set NAME` messages does not count as a message that writes table NAME
   (`pd_msg_may_write`, the `pd_array_data` check).
4. **Refused**, each naming the box: a `set` with no argument (Pd's bad-arguments error); a `set` whose argument is not
   one constant plain symbol (a number, a `$`, two atoms); a `set` naming no table of the patch (Pd posts "no such
   array" on the next float); a box with more than one table, one of which `array size` resizes at run time (the
   combination is not built: "re-targeted by a `set` over table `T`, which `array size` resizes at run time"); a `set`
   naming another table that reaches the box other than from a message box wired to its inlet 0 (a relay such as `t a`,
   a `send`; `PD_TAB_SET_REFUSAL`, its text extended to say so). A signal reader (`tabread~` ...) over a table a `set`
   message box names keeps lower's own refusal ("a message box names it", eval/tabsig.rs, not changed here).
5. **The loadbang-list route.** A `tabread` in a patch that sends a list to a table's name keeps its route (plan.rs); a
   `set` there matches libpd (inf dB, 2/2 trace lines, both pd modes).
6. **Layout.** New cells only for a box with a `set` naming another table. hvcc-mode release irdiff identical; in libpd /
   pdlang mode 6 default rows differ, each holding a `set` into a control table box: FascinationMachineIV (its
   `quantizer2` abstraction's `[set major_scale(` into `tabread minor_scale`; the fmpd gate holds it at 146.53 dB),
   fm9's `e73b_queue_set_other_table` (refused before the change) and `p73b_root_graph_queue_counter`, and the p167
   probes in the default rows.

Probes (the p167 rows of the compliance suite, `tests/cases/vanobj.mk`): a `tabread` and a `tabread4`
switched between tables of different lengths and back, a `tabwrite` switched and read back by `tabread`, `array sum` /
`get` / `max`, three candidate tables (`#X array`, `table`, `array define`) with `set NAME, F` boxes, two boxes
re-targeted to each other's table, the `set` from a loadbang, a metro and host `[r pin]` / `[r pinb]`.

## 58. A constant `set` re-targets `tabread~` / `tabread4~` in libpd / pdlang mode

Pd 0.56-5 (pure-data f009fd8d `src/d_array.c`): `tabread_tilde_set` / `tabread4_tilde_set` store the name and look the
table up at the `set` (`tabread_tilde_dsp` does the same at DSP start; no table: "no such array" and zeros). A float
into the signal inlet is the index. The queue-coupling refusal is `PD_SIGOBJ_COUPLING_REFUSAL` (plan.rs: a message
into a signal object that is not a queue target; a patch with a `value` / `v` box keeps its own text). hvcc mode is
unchanged.

1. **Candidates** (`pd_tab_set_names`, section 57's rule): the reader's own table first, then every table a `set NAME`
   in a message box wired to its inlet 0 names, in order. Only a message box of `set` messages with no remote part
   whose every connection goes into inlet 0 of a `tabread~` / `tabread4~` re-targets a reader
   (`pd_sigset_box`, prims.rs); a reader with any other control edge keeps its refusal ("a message reaches its inlet"
   in lower, the queue-coupling text in plan.rs).
2. **Cell** (`q_tabsel_target`, build_queue.rs; `QSim::send_sig_tabsel`, qsim.rs): a re-targeted reader has one cell,
   0 at creation (its own table). `set NAME` stores NAME's position in the candidate list at the message, as Pd looks
   the table up at the `set`; the signal loop reads the cell every sample, so the new table is read from the
   sample after the delivery (the queue delivers a timed or loadbang message at its tick start, a host message at its
   offset). The cell is kept in `QueuePlan::tabo_cells` (the node's cell list `QueueRt::tabo_words`, which only
   `tabosc4~` nodes used; queue.rs is another file's) and found by the reader's node.
3. **Sample loop** (`TabSig::alts`, `tabsig_read_sel`, eval/tabsig.rs): `TabSig` carries the other candidates; the
   reader computes its own table's read and each candidate's read (each clamped to its own length, `tabread4~`'s
   fewer-than-4-points rule per table, a candidate over a control-written table reads its queue cells) and picks one by
   the cell with a `select` chain, no branch. A reader with no `set` is unchanged (`alts` empty). The `set` boxes'
   edges are dropped from the reader's signal fan-in (resolve.rs `resolve_fanin`) and `writer_of` ignores a
   `set NAME` box of this kind (it names a table and writes none).
4. **Refused**, each naming the reader or the message box: a `set` with no argument; a `set` whose argument is not
   one constant plain symbol (a number, a `$`, two atoms); a `set` naming no table of the patch (Pd posts "no such
   array"); a candidate that `array size` resizes ("re-targeted by a `set` over table `T`, which `array size` resizes at
   run time"; not built, as section 57); a candidate a `tabwrite~` writes ("which a `tabwrite~` writes (a re-targeted
   reader over a `tabwrite~` table is not built)"); a float, or a `set` relayed by another object (a `t a`) or sent by a
   box that also feeds another object, into the reader (the existing refusals). `tabosc4~` / `tabplay~` `set` stay
   refused.
5. **Not verified.** What Pd does to a reader after its table is resized following a `set` (the old pointer may be
   kept until the next `set` or DSP start): not read in the source, so no resized table is a candidate. A `set` that
   a host message delivers inside a 64-sample tick is applied at its sample, as the other queue cells are (the
   probes' host messages arrive at block starts).

Probes (the p169 rows of the compliance suite, `tests/cases/vanobj.mk`): 11 patches, `tabread~` and `tabread4~`
over tables of 3 to 10 points switched and back from a loadbang, a metro and host `[r pin]` / `[r pinb]`, a `table`
a control `tabwrite` fills, two readers, a box of two `set`s, a `set` of the reader's own table.

**Writer note.** This section's reader `set` and section 59's writer `set` are the two halves of
one design. The refusal in point 4 above ("a candidate a `tabwrite~` writes") is KEPT, not narrowed: a reader
whose OWN `set` candidate is a table a `tabwrite~` writes is still refused here. The separate case a reader reads a
table a `tabwrite~` `set`-re-targets (so the reader resolves to the writer's candidate slot, section 59 point 3) is
NEW and accepted; it is not this section's refusal.

## 59. A constant `set` re-targets a signal `tabwrite~` in libpd / pdlang mode

The writer parallel of section 58: a constant `set NAME` (a plain symbol, from a message box on any queue route) into
inlet 0 of a `tabwrite~` re-targets the writer, so from the next block it records its input into table NAME. Pd 0.56-5
(pure-data f009fd8d `src/d_array.c`): `tabwrite_tilde_set` (d_array.c:223) calls `arrayvec_set`, resolving the named
array AT THE SET, and `canvas_update_dsp` only when the channel count changes (d_array.c:230); `tabwrite_tilde_perform`
(d_array.c:187) writes the input from `d_phase` (set by `bang` / `start`, d_array.c:205) up to the resolved array's
length, one-shot (`d_phase = MAX_PHASE` at the end, d_array.c:210). So a single-channel `set NAME` swaps which table's
run-time slot the writer records into, and the write length follows the new table's length. hvcc mode is unchanged (C3).

1. **Candidates** (`pd_tab_set_names`, section 57's rule, already generic over a reader or writer node): the writer's
   own table first, then every table a `set NAME` message box wired to its inlet 0 names, in order. A `set` box is a
   re-target only when it names at least one real alternative table (`q_tabsel_target`, build_queue.rs); a `set` that
   names only the writer's own table or an unknown table is NOT a re-target and falls through to the writer path's
   existing `set`-into-`tabwrite~` refusal (`PD_TABW_SET_REFUSAL`). The writer still takes `bang` / `start` / `stop`
   on the same inlet (`q_tabw_target`), so it keeps both a command cell and the selector cell.
2. **Cell** (`q_tabsel_target`, build_queue.rs; `QSim::send_sig_tabsel`, qsim.rs): a re-targeted writer has one
   selector cell, 0 at creation (its own table). `set NAME` stores NAME's position in the candidate list at the
   message (Pd resolves the array at the `set`); `bang` / `start` / `stop` go to the command cell. The selector cell is
   kept with the `tabosc4~` phase cells in `QueuePlan::tabo_cells` (a node is one class: none has both), found by the
   writer's node.
3. **Sample loop** (`TabW::alts`, `tabw_sample` / the `tabw_sample_sel` dispatch, eval/tabsig.rs; `build.rs` allocates
   one `PdTab` run-time slot per candidate, keyed `(writer node, k+1 as f32, PdTab)`, each initialised to its own
   table's data and length): the writer reads the selector cell and records this sample into the selected candidate's
   slot only, clamped to that candidate's length; the non-selected tables keep their phase (Pd only touches the
   resolved array). A reader (`tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`) of a table the writer `set`-re-targets
   resolves to the writer's slot for that candidate (`tabw_set_writer`), so it reads what the re-targeted writer wrote;
   this requires the reader to run before the writer in Pd's DSP order (the same bar as the own-table writer,
   section 57: the per-sample body cannot show the whole tick's writes to a reader Pd runs after it).
4. **Refused**, each naming the writer or the message box (the `pd_tab_set_names` refusals of point 1 are reused, not
   restated): a `set` naming a table another `tabwrite~` or a control writer also writes (two writers); a
   candidate written at run time by any other object (another `tabwrite~`, a control `tabwrite` / `array`, a `send` /
   `qlist`) — a run-time-written candidate the writer would also record into is not built, only a read-only
   patch table is a candidate; a reader Pd runs after the writer (point 3). A `set` into `tabplay~` stays refused.
5. **Resolution self-reference.** Because a reader of a re-targeted table resolves to the writer's slot
   (`tabw_set_writer`), and the writer resolves its own candidates (`tabw_alts`), the two must not recurse into each
   other: `tabw_set_writer` gets a candidate's slot index from `pd_tab_set_names` directly (own at position 0, each alt
   at `k+1`), not from `tabw_alts`, and short-circuits when the "reader" node IS the writer; `tabw_alts` treats a
   candidate whose resolved writer is THIS writer as the expected self-reference, only a DIFFERENT writer is a
   two-writer refusal. (Before this, the resumed implementation overflowed the stack on a reader over a re-targeted
   table; the regression test is `tabwset_tests::reader_over_retargeted_table_lowers_no_recursion`.)

Probes (the p170 rows of the compliance suite, `tests/cases/vanobj.mk`): 8 patches, a `tabwrite~` switched
between tables of different lengths and back (and among three) from a loadbang, a metro and host `[r pin]` / `[r pinb]`,
read back by a `tabread~` / `tabread4~` ordered before the writer; two independent writers, a one-box-two-`set`s, a
length-clamp row. Each inf dB vs libpd with a line-exact trace in both pd modes.

## 60. A constant `symbol` re-targets an `array` subcommand box in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d):

- A named `array size` / `sum` / `get` / `set` / `quantile` / `random` / `max` / `min` box makes its last inlet a symbol
  inlet on its table name (`src/x_array.c`: `symbolinlet_new(&x->x_tc.tc_obj, &x->x_tc.tc_sym)`, `:412` and `:547`;
  a `-s` struct box gets a pointer inlet instead). `array define` has none. The name inlet is inlet 1 of `array size`,
  inlet 2 of `sum` / `get` / `max` / `min` / `set` / `random`, inlet 3 of `quantile`.
- The inlet only stores the name (`src/m_obj.c` `symbolinlet_symbol`; anything but a `symbol` is "inlet: expected
  'symbol' but got ..."; a `symbol` with no argument stores the empty name, `pd_typedmess`). Every operation looks the
  table up by that name (`array_client_getbuf`, `:285-300`) and, with no such table, posts "array: couldn't find
  named array" and does nothing. The box's onset `x_onset`, count `x_n` and `array random`'s `x_state` belong to the
  box, not to the table.

How pdlang lowers it (hvcc mode keeps the class refused):

1. **Candidates** (`pd_array_names`, prims.rs): a box's tables are its own (first) and, in order, every other table a
   `symbol NAME` names in a message box wired to its name inlet (each local message of the box, `split_msg`). Each
   candidate is checked as the box's own table would be (`pd_array_specs`: `pd_array_data`, the caps, `array get`'s
   range), on the patch before the queue expansion (`build_queue`'s `QSim::arr_spec` holds one spec per candidate).
2. **Cell and dispatch** (`QSim::pd_array_q`, qsim.rs): a box with more than one table gets a cell holding the index of
   its current table (0, its own, at creation; `QSim::arr_sel`). A `symbol NAME` into the name inlet stores NAME's index
   (`QSim::pd_array_name_q`); a message into inlet 0 loads the cell and runs the existing lowering (sections 49, 51,
   55, 56) once per table, each under a `QCond::BitsEq` branch (as section 57). A float into an onset or count inlet
   stores the box's cell with no dispatch. A read-only table's constant result tables are keyed by the table too. A
   box with one table has no cell: a `symbol` of its own table is a no-op.
3. **Writes** (`pd_ctl_writes`, `pd_mtab_init`): every table a re-targeted `array set` can write is a run-time table
   (section 50), so its other readers read the cells the writes land in. A message box of `symbol` messages whose every
   connection goes into an `array` name inlet (`pd_arrname_box`) does not count as a message that writes the table it
   names (`pd_msg_may_write`).
4. **Refused**, control layer first, each naming the box: a connection into the name inlet from a message box that is
   not a list of messages (a connection from any other object is a run-time name, section 71); a message there other
   than `symbol NAME` (a float, a bare symbol, `set ...`); a `symbol` with no argument;
   a `symbol` whose argument is not one constant plain symbol (a number, two atoms; a `$k` is a run-time name, section
   71); a `symbol` naming no table
   of the patch; a box with more than one table, one of which `array size` resizes at run time (also a resizing `array
   size` re-targeted itself: "re-targeted by a `symbol` over table `T`, which `array size` resizes at run time"); a
   `-s` / `-f` struct box (its own text, section 49). At run time, a message into the name inlet that is not a
   candidate's `symbol` is refused too (`pd_array_name_q`).
5. **Limits.** A signal reader (`tabread~` ...) over a table only a `symbol` message box names keeps lower's own
   refusals (eval/tabsig.rs, not changed here). A `list NAME` into the name inlet (Pd's `pd_defaultlist` makes it a
   `symbol`) is refused as a message other than `symbol NAME`.
6. **Layout.** New cells only for a box with a `symbol` naming another table. Release irdiff (against the base build, default
   rows plus `--sel array`): hvcc mode identical; in libpd / pdlang mode only the 12 p190 probes differ (refused on
   the base).

Probes (the p190 rows of the compliance suite, `tests/cases/vanobj.mk`): `array size`, `sum` (with a
run-time onset and count), `get`, `max` / `min` (one message box re-targeting both), `set` (writing the other table,
read back by `array get` and `tabread`), `quantile` and `random` switched between tables of different lengths and
back; three candidates (`#X array`, `table`, `array define`) from a loadbang; the `symbol` from a metro and from host
`[r pin]` / `[r pinb]`; a table a metro `tabwrite`s read through the re-target; two boxes re-targeted to each other's
table. Each inf dB vs libpd with a line-exact trace in both pd modes. Unit tests:
`crates/pdlang-control/src/control/arrname_tests.rs`.

## 61. `tabread~` / `tabread4~` / `tabosc4~` over a table `array size` resizes in libpd / pdlang mode

Pd 0.56-5's rule (pure-data f009fd8d):

- A resize (`garray_resize_long`, `src/g_array.c:1327`, section 56) runs in the control tick, before the DSP of that
  tick. `array_resize` bumps the array's `a_valid`, so every gpointer to it fails `gpointer_check`.
- `tabread~` / `tabread4~` (and `tabplay~` / `tabwrite~`) take the array at each perform (`dsparray_get_array`,
  `src/d_array.c:29`): the failed gpointer is re-acquired by name, with the current `a_n` and vector. `tabread~` clamps
  its index to `n - 1`; `tabread4~` outputs zeros when `n - 3 < 1` and clamps to `1 .. n - 3`.
- `tabosc4~` caches its vector and `x_fnpoints = n - 3` at its dsp method (`tabosc4_tilde_set`, `src/d_osc.c:509`),
  which marks the array `x_usedindsp` (`garray_usedindsp`, :531). A resize of such an array calls `canvas_update_dsp`
  (`src/g_array.c:1338`; with DSP on: `canvas_stop_dsp` + `canvas_start_dsp`, `src/g_canvas.c:1511`): the whole chain
  is rebuilt and every object's dsp method runs again, so `tabosc4~` takes the new length before the next perform. Its
  phase `x_phase` (a fraction of the table) is kept. At a length whose `n - 3` is not a power of two Pd posts an error
  and the oscillator outputs zeros.
- The rebuild re-runs every dsp method. The ones pdlang lowers keep their state (each one read at f009fd8d: filters,
  oscillators, delays, `env~`, `vsnapshot~`, `fexpr~`, `lop~` only re-derives its coefficient, a buffer is re-allocated
  only when the block size changes), except a re-blocked sub-patch's `inlet~` / `outlet~` (`vinlet_dsp` /
  `voutlet_dsp` reset their buffer positions, `src/g_io.c`) and the `pd-dsp-stopped` / `pd-dsp-started` bangs.

How pdlang lowers it (hvcc mode keeps `array` refused):

1. **The length cell.** A resized table's length cell (section 56) is listed in `QueuePlan::mtabs` after the table's
   own entry, under `pd_mtab_len_key(NAME)` (a key starting with a NUL byte, which no Pd symbol holds): `(key, cell,
   1)`. `QueueRt::mtab_words` carries it to the signal code; `eval/tabsig.rs` `mtab_len` loads it (an f32 holding an
   integer) as an i32, `None` for every other table, whose IR is unchanged.
2. **`tabread~` / `tabread4~`** (`tabsig_sample_len`): the clamps use the loaded length (`n - 1`, `n - 3`) in place
   of the constant; `tabread4~` over a capacity of 4 or more selects 0 when the length is under 4 and then reads at
   index 1, inside the cells. A `set`-re-targeted reader's candidates are each read at their own length.
3. **`tabosc4~`** (`tabosc_sample`): `x_fnpoints` (f64 and f32), the index mask, `UNITBIT32 * fnpoints`, `(fnpoints -
   1) * UNITBIT32` and `x_finvnpoints` (`(float)(1. / npoints)`) come from the loaded length by the same IEEE
   operations as the constants (all exact but the division, rounded as Pd rounds it). The queue changes the cell only
   between ticks, so a whole tick runs at one length, as Pd's perform does.
4. **Refused**, each naming the box and the table: a `tabosc4~` over a table resized to a length Pd's
   `tabosc4_tilde_set` rejects (`PD_RESIZE_TABOSC_LEN_WHY`); a `tabosc4~` over a resized table in a patch with
   `block~`, `switch~` or a `receive` of `pd-dsp-started` / `pd-dsp-stopped` (`PD_RESIZE_TABOSC_DSP_WHY`, the DSP
   restart's effects, not modelled; a message-driven `switch~` is refused earlier by the queue); a `tabplay~` (its play
   end and done bang would follow the length), a `tabwrite~` (its recording would be cut at it), a `tabreceive~` or a
   `tabsend~` over a resized table (`PD_RESIZE_SIG_CLASSES`).
5. **Layout.** One `mtabs` entry and no new cell (the length cell exists since section 56). Release irdiff (against
   the base build, default rows, the p191 probes among them): hvcc mode identical; in libpd / pdlang mode only the 10 p191
   probes differ (refused on the base).

Probes (the p191 rows of the compliance suite, `tests/cases/vanobj.mk`):
`tabread~` over a table grown past its old end (an `array set` writing the new points), shrunk to 1 and grown back;
`tabread4~` with and without a signal onset over lengths under 4 and back; `tabosc4~` running while its table takes 7,
11, 19 and 35 points, and over a `table` a metro `tabwrite` writes while another metro resizes it; resizes from a
loadbang (before DSP starts), a metro and host `[r pin]` / `[r pinb]`; a written table read after a resize; a `table`
and an `array define`. Each inf dB vs libpd with a line-exact trace in both pd modes. Unit tests:
`crates/pdlang-control/src/control/arrsizesig_tests.rs` (the refusals, the plan entry) and
`crates/pdlang-codegen/src/lower/eval/arrsizesig_tests.rs` (the JIT against the scalar models at each tick's length).

## 62. hvcc-mode `tabosc4~`

hvcc's `tabosc4~` is not Pd's 4-point oscillator. mainline hvcc 0.17.3's
`interpreters/pd2hv/libs/pd/tabosc4~.pd` (read whole):

- Inlet 0, `inlet -~>`, feeds a heavy `phasor` (no argument: frequency 0) and a `__switchcase set`; inlet 1, `inlet`,
  feeds the phasor's phase inlet. The phasor is the one libs/pd/phasor~.pd builds: `__phasor~f` when a signal reaches
  inlet 0, else `__phasor_k~f` (HLangPhasor.py). Its output is in [0, 1).
- A `loadbang -1` -> `__var $1` -> `[table $1 size(` -> `system` -> `- 2` sets the right inlet of a `*~`: c =
  phase * (n - 2), n the table's hvcc length. `__floor~f` = f, `__cast~fi` = i, `__tabread~if` at i and at
  `__add~i` (i, `__var_k~i 1`), then `-~` / `*~` / `+~`: out = b[i] + (b[i + 1] - b[i]) * (c - f). The `*~` has one
  connection per inlet and feeds only the `+~`, so hvcc's fma_replacement makes it one `fmaf(b[i + 1] - b[i], c - f,
  b[i])`. Since c is in [0, n - 2], i + 1 <= n - 1: no clamp is needed, and none is applied. At n = 1, c is in (-1, 0]
  and i = -1 reads before the table.
- A `set NAME` (`__switchcase set` -> `slice 1 1`) re-points both `__tabread~if`s and stores the name in the `__var`,
  but nothing bangs the `__var` again: the multiplier keeps the first table's n - 2.

How pdlang lowers it (`lower/eval/tabsig.rs` `expand_hv_tabosc`, a front-end pass after the graph checks; libpd /
pdlang mode keep Pd's `tabosc4~`, sections 53 and 61):

1. **The split.** Each hvcc-mode `tabosc4~` becomes a `phasor~` (no argument) that takes every edge into the
   `tabosc4~` (re-pointed in place, so each inlet's fan-in order is kept) and feeds the `tabosc4~` node, which keeps
   its index and outlet. The `phasor~` gets the next free ordinal of the `tabosc4~`'s canvas: in hvcc's signal order
   (`lower/hv_order.rs`) it runs after the parents of the `tabosc4~`'s inlets and before the reader, where the
   abstraction's body runs. The static schedule, the run-time queue and the signal-mode arms then drive the phasor as
   any `phasor~` (a frequency message, a signal, a receive, the phase inlet).
2. **The reader** (`lower/resolve.rs` `resolve_hv_tabread`): `Mul(phase, n - 2)`, `Floor`, two `TabRead`s of the
   integral index (pd-mode reads are the identity there) and one `Fma`, keyed like `tabread4~`'s. The table is the one
   `tabread~` reads (`hv_table`): hvcc's length and contents, or the run-time slot of the one top-level `tabwrite~`
   that writes it under its order rule (a `tabosc4~` counts as a reader there, `hv_tabw_table`).
3. **Refused**, each naming the `tabosc4~` with `HV_TABOSC_REFUSAL`: no table name, a second argument, a connection
   past its two inlets and one outlet, a signal into the phase inlet, a signal beside a message on inlet 0, a `set`
   message box into inlet 0, a table of 1 point, every table `hv_table` refuses (none of that name, an `@hv_table`, no
   points, another writer); a table a control `tabwrite` / `array` / `soundfiler` writes is refused first by the
   control layer (`plan.rs`, the same prefix from `control/msg.rs`), but for a table control `tabwrite` boxes alone
   write in a patch the run-time queue holds, which the reader reads from the queue's cells (`hv_mtab_entry` takes
   such a patch to the queue when nothing else does); the prefix names that table too. A `set` that a control object computes (not a message box)
   goes to the phasor only, and the table is not re-pointed as hvcc's `__switchcase` would: not detected. A diagnostic of the phasor's
   own (e.g. the queue's) names a `phasor~` with a node number past the patch's boxes.

Probes (the `p192` rows of the compliance test suite, `tests/cases/tabsighv.mk`, against hvcc's own C, the hvcc
goldens of `tests/README.md`): a frequency message at load, a signal, an FM signal over a
37-point table, a receive sent at load and changed twice, a negative frequency, 4- and 5-point tables, a 2-point table, a
1000-point table at 5 kHz, the last points (a phase just below 1), a table a `metro`-restarted `tabwrite~` writes, the
phase inlet, and a mix (a user's `*~` -> `+~` after two oscillators, an unconnected frequency inlet). Each is bit-identical to hvcc's
native build (`exact`); each was inf dB vs hvcc native and wasm when lowered. Unit tests: `crates/pdlang-codegen/src/lower/eval/hvtabosc_tests.rs` (the JIT against the model
of hvcc's graph for both phasor forms and five table sizes, the fused interpolation, the split's shape, each refusal).

## 63. Run-time symbol values in libpd / pdlang mode (docs/DESIGN-symbols.md step S1 part 1)

A symbol chosen at run time is an id into the plan's static symbol table (`QueuePlan::syms`, id 0 the empty symbol),
carried as `QAtom::Id` (a payload word `QShape::I` when scheduled) and held as the id's f32 value. The pd-mode queue
expands `[symbol]` into one primitive (`@hv __pd_symbol`, `queue_libs.rs`; the static and timed paths keep their
expansion) whose cell holds the id; `sel` / `select` compares it under `QCond::BitsEq` with each symbol argument's id,
first case first, the reject outlet passing it on; `print` reads its string from the rodata table. Before any object's
dispatch, `QSim::takes_sym_id` refuses a message holding an id at every object that does not lower one
(`QUEUE_SYMID_REFUSAL`), so no other lowering sees one. Semantics, refusals and probes: `control/symvals.rs`'s module
doc and docs/DESIGN-symbols.md section 5.

## 64. Run-time symbol relays in libpd / pdlang mode (docs/DESIGN-symbols.md step S1 part 2)

The pd-mode queue passes a run-time symbol through more of Pd's message objects; hvcc mode is unchanged (release
irdiff, hvcc mode: 0 differing). In `QSim` (`control/qsim.rs`, the code in `control/symvals.rs`):

- **Message boxes.** `send_msg_box` reads `$k` from `symvals::pd_dollar_args`: a `symbol` message's argument, or a
  message holding an id without its selector (Pd's `message_symbol` / `message_list`). A `$1` that is an id at the
  head of the result makes a message whose selector is a run-time symbol (`QAtom::Id` at element 0).
- **`trigger`.** The pd modes take Pd's casts, `s` and `l` included (`msg::trigger_casts_pd`); a `float` message is
  first its float (`qsim::pd_trigger_qmsg`: a bare `float` 0); an `s` outlet sends `symbol <first atom>`
  (`QSim::pd_trigger_s`), an `l` outlet the message's atoms as a list (`qsim::pd_trigger_ql`); for another constant
  selector each `f`, `s` and `l` outlet posts Pd's `trigger_anything` text (`QSim::pd_trigger_any_qpost`, an `error`
  print) and sends nothing. A message with a run-time selector converts only to `a` / `b` (any other outlet is
  refused).
- **`route`.** Before hvcc's `__switchcase` logic, `QSim::pd_route_sym` takes a `symbol` message (a `symbol`
  argument's case receives `symbol x`, sent from its `__slice`'s outlet so the slice does not drop the selector;
  otherwise the reject outlet) and a run-time selector (`sel_id`'s compare chain over the symbol arguments, each case
  through its `__slice`, which `takes_sym_id` admits only inside a `route`). A run-time selector into `sel` is refused.
- **Expansions** (`control/queue_libs.rs`, pd modes): a `pack` with a symbol slot is `symvals::pd_pack_tmpl` (hvcc's
  `__pack` shape with `s` slot arguments; `QSim::pd_pack_q` keeps a cell per slot, a symbol slot's initial value the
  id of `symbol`), and a one-argument `sel` / `select` whose right inlet is connected is `@hv __pd_sel1`
  (`symvals::pd_sel1_tmpl`, `QSim::pd_sel1_q`: one cell, a run-time `==` against it). Every other `pack` and `sel`
  keeps its expansion, so their IR is unchanged.

No new state kind: the cells are ordinary 4r cells holding an f32 (a float or an id's value), and no queue payload
changes, since none of these objects schedules a message. Probes: the p194 rows of
`tests/cases/vanobj.mk`; unit tests: `control/symvals_tests.rs`.

## 65. Read-only `text` in libpd / pdlang mode (docs/DESIGN-symbols.md step S2 part 1)

A libpd / pdlang-mode patch with a `text` box takes the run-time queue (`ControlPlan::build`, after the `array`
route), once `text::pd_text_shape_refusal` has refused every shape it does not build by name; the class check
admits the class in the pd modes only, so hvcc mode is unchanged (release irdiff, hvcc mode: 0 differing).

- **Contents.** The front end (`pdtree.rs`, the flat record parse) gives the `#A` record after a `text define` to
  that node's `body` (`set` first); `text::text_lines` splits it at `\;` / `\,` as Pd's `text_nthline` finds lines.
- **No state.** A read-only text is rodata: `QSim::pd_text_q` registers, per text and only where a run-time read
  needs them, `QueuePlan::tables` holding every line atom's value (a float, or a symbol's id in `QueuePlan::syms`),
  each line's first atom, length and terminator, and each line's (or each field window's) shape index. Only a
  `text get` whose field inlets are connected holds two 4r cells (`x_f1`, `x_f2`).
- **A read.** A constant line is a constant message. A run-time line `f` is tested as `f > -1 && f < lines` (Pd's
  int truncation), the line index is a `QE::PdIdx`, and the reader dispatches with `QCond::BitsEq` on the shape
  index it reads to one message per shape, each atom a `QE::TabRead` of the value table (`QAtom::Id` for a symbol).
  A field request computes `startfield + nfield <= length` at run time; a run-time count dispatches on the count
  first. `TEXT_SHAPE_CAP` bounds the shapes of a text and of one reader's dispatch.

Semantics, refusals and Pd citations: `control/text.rs`'s module doc. Probes: the p195 rows of
`tests/cases/vanobj.mk`; unit tests: `control/text_tests.rs`.

## 66. Whole-text clients of a read-only `text` in libpd / pdlang mode (docs/DESIGN-symbols.md step S2 part 2)

`text tolist`, `text search` and `text sequence` over a read-only text, on the same route as section 65 (hvcc mode
unchanged: release irdiff, hvcc mode, 0 differing).

- **`text tolist`.** A bang emits one constant message: the binbuf's atoms, its terminators the symbols `;` / `,`
  (`text::tolist_msg`). The pd-mode `print` arm writes a constant symbol argument as Pd's `atom_string` does (a
  backslash before `;`, `,`, `\`, a space, `$` + digit), so the trace matches libpd's `\;` / `\,`.
- **`text search`.** Constant input atoms (and no `range` message in the patch) are searched at compile time
  (`text::search_const`, Pd's loop). Otherwise the dispatch unrolls the lines `text::search_lines` gives (Pd's walk:
  the last atom of an unterminated text is left out): a line whose fields have the wrong types, or a constant key
  cannot pass, is dropped; the others test their run-time keys (`QCond::NonZero` / `BitsEq` on compares, a symbol id
  against the line's id) and update one 4r cell holding the best line. When an earlier line may already be best,
  each deciding key's verdict (1 replace, -1 keep, 0 next key) is f32 arithmetic on 0 / 1 compares, the best line's
  field read from the value table through the offset table (a constant when one line can be best). A patch holding
  a message `range` gives every search two more cells, `x_onset` and `x_range` (`text_search_range`'s clamp, NaN as
  x86's INT_MIN), tested per line.
- **`text sequence`.** The compiler walks the states `(x_onset, x_lastto, x_eaten)` the box can reach
  (`text::seq_states`: from the end and from each line start) and each state's `text_sequence_doit` step
  (`text::seq_doit`): a constant message out of an outlet or to the receivers of a `-g` line's name (`bus`, Pd's
  order). Every step moves to a later onset, so the list method's loop (`x_loop` until a wait or the end) is one
  pass over the states in order; the box holds two 4r cells, the state index and the state the loop is at (-1:
  stopped, as a wait, the end, `step` and `stop` leave it, so a message the wait or end outlet sends back into the
  box reads what Pd's loop would). `step` is one `BitsEq` chain on the state; `line` a store (a constant line's
  state, or a `QE::TabRead` of the line-to-state table under the range test). A line output that can reach the box
  again in the same message is refused (a walk over wires and sends that stops at a `delay` / `pipe`). The front
  end's port table (`pdtree::vanilla_ports`) gives `text sequence` its outlets from its flags, so a wire from a
  `-w` box's end outlet is no bad connect.

Semantics, refusals and Pd citations: `control/text.rs`'s module doc. Probes: the p196 rows of
`tests/cases/vanobj.mk`; unit tests: `control/text2_tests.rs`.

## 67. `makefilename` over finite input sets in libpd / pdlang mode (docs/DESIGN-symbols.md step S5 part 1)

A libpd / pdlang-mode patch with a `makefilename` goes to the run-time queue (plan.rs, as `text`): the static
loadbang schedule carries floats and constant symbols only, and a made symbol is an id of the queue's symbol table
(section 63), so a box fed only by constant loadbang messages takes the queue too. hvcc mode is unchanged (the class
stays refused; release irdiff, hvcc mode, 0 differing).

- **Strings.** Every string is made by the compiler with glibc's `sprintf` rules (`makefilename::mkfn_float` /
  `mkfn_symbol` / `mkfn_bang` after Pd's `_formatscan`), pinned by a unit test against a table the image's glibc
  printed. A constant input (a float, a symbol, a bang, a one-atom or longer list's first atom) is the constant
  `symbol` message of its string; an empty string sends nothing.
- **Domains.** A run-time input's set comes from Rule I's interval analysis (section 41's `range_facts`), run on
  probe generations before the plan's two passes (`build_queue::bq_mkfn_domains`): a probe records each box's input
  value with a `QE::TabRead` of a recording table, the analysis gives its interval per box (the join over every
  site), and the next probe gives a box whose domain is known an output in the interval of its strings' ids (a
  `QE::PdIdx` plus the lowest id), so a `makefilename %s` fed by another box gets a finite id set one round later.
  The rounds stop when the domains are stable (`MKFN_ROUNDS`, 8; an id domain that never settles is open); the plan
  starts from the last probe's symbol table, so every id keeps its value. Rule I bounds `%` and Pd's `mod` by
  their divisor (`Iv::int_mod`), which makes a counter's `% 60` / `mod 1000` finite.
- **Lookup.** An integer conversion of a float in `[lo, hi]` reads the id of the string of `(int) f` from one
  rodata table per box (`QueuePlan::tables`, at most `MKFN_SET_CAP` = 4096 entries): `QE::PdIdx` of `f - lo` for a
  non-negative range (a negative `f` clamps to entry 0, as `%u`'s 0 and `(int)` of `-1 < f < 0`), the difference
  of the clamped indices of `f` and `-f` otherwise. `%s` of an id reads the string of each id in the analysed id
  range the same way; a number conversion of an id is the constant string of 0. A table holding the empty string
  sends under `QCond::BitsEq` on id 0.

Semantics, refusals and Pd citations: `control/makefilename.rs`'s module doc. Probes:
the p197 rows of `tests/cases/vanobj.mk`; unit tests: `control/makefilename_tests.rs` and the
glibc table `crates/pdlang-control/testdata/mkfn/glibc_rows.tsv` (made by `glibc_rows.c` beside it).

## 68. Send-name switches and `makefilename`'s `set` in libpd / pdlang mode (docs/DESIGN-symbols.md step S5 part 2a)

A libpd / pdlang-mode patch with a send-name switch (`symvals::pd_name_switches`: a nameless `s` / `send` with a
connected right inlet, a message box with a `;` target `$k`, a nameless `value` with a connected name inlet) goes to
the run-time queue (plan.rs, as `makefilename`), and the queue's domain analysis (section 67) runs for it too. hvcc
mode is unchanged (release irdiff, hvcc mode, 0 differing).

- **The id's set.** The id that names the target is recorded in the probe generations (`MkKind::Name(k)`, `k` the
  `;` part, 0 for a `send` or a `value`), so the analysis bounds it to an id range of the plan's symbol table; an
  unbounded range or one wider than `MKFN_SET_CAP` is "an id from an open set" (`PD_NAME_OPEN_REFUSAL`). A probe
  generation switches over every candidate of a `;` part or a `value`. A nameless `send`'s probe switch
  (`QSim::probe_send_names`) expands only the candidates in the range the round before gave it: none in the first
  round, all of them when that range is open. So the domains grow from the empty set, and a send whose cell never
  holds the name of a receive that drives it is not expanded into that receive (a `metro` whose `[r pin]` an
  in-patch `[s pin]` also feeds, sending through `[symbol foo( -> [t b s]` into the nameless `s`, builds: the
  `pnsq_*` rows). A send whose range really holds such a name (`[symbol pin(` stored into it) is a synchronous loop
  (in Pd a recursion without end): the depth refusal names the send and the name (`PD_SEND_LOOP_NOTE`). The range
  is an interval of ids: a name whose id lies between two names the cell can hold is a candidate too, and when its
  receive drives the send the patch is refused although Pd never sends to it.
- **The switch.** `If (QCond::BitsEq(id, k))` over the candidates whose ids lie in the range, in id order, each
  case the constant-name send (`QSim::send_to_name`, the `s` arm's body: the name's receives in bus order, a list
  into a table's name). A `send`'s candidates are the names its patch's receives bind; any other id sends nothing
  (`send_*`'s `if (x->x_sym->s_thing)`). A `;` part's other ids of the range are Pd's `binbuf_eval` post, a print
  line `error: <name>: no such object`. A range holding a name a table, `text`, delay line, `catch~`, `send~` or a
  `value` without a `vcommon` receive binds is refused (`PD_NAME_BIND_REFUSAL`): Pd would send to that object.
- **`send`.** One cell holds the name's id, 0 (the empty symbol, `x_sym = &s_`) at creation; a symbol (or a
  one-symbol list) into the right inlet stores it (`symbolinlet_new`).
- **`;` targets.** A box with a `$k` target is read as `binbuf_eval` reads it (`symvals::pd_semi_parts`, the box
  left by `lower_pd_sends`): its local messages to the outlet, then each part's messages (`,` keeps the target) to
  its target; `$k` comes from the incoming message (`pd_dollar_args`), a constant symbol is a constant target.
- **`value`.** A cell holds the id of the box's name and a private cell its own `vcommon`: a name a named `value`
  binds shares that name's cell (`pd_value_cell_node`); any other name is a `vcommon` only this box holds, made at 0
  by `value_get` and freed by `value_release` when the box leaves it, so every `symbol` into the name inlet sets the
  private cell to 0. **The load-time fold** (`symvals::pd_value_folds`): when every nameless `value`'s name inlet
  gets one constant `symbol` message firing once at load (a chain from a fed-less `loadbang` through `trigger`s,
  `pd_fires_once_at_load`), each box holds that name from the load on: its cell is the name's (a named `value`'s
  shared cell, or one fold cell per name the folded boxes share, `fold_cells`) and its name cell is that id. A fold
  name no named `value` binds but the patch sends to gets a generated `[r name]` into an `@pd vfold` node
  (`build_queue.rs` `bq_pd_vfold_nodes`) that stores a float into the fold cell once the bind has happened (a flag
  cell the load-time `symbol` sets), its bus serial after every creation-time receive (`plan::pd_load_bind_serial`:
  `value_get`'s `pd_bind` puts the vcommon at the head of the bus). A re-bind another object would see (a send to
  such a name, a second switched nameless `value`; with the fold, a name set twice or while the patch runs that a
  send or `;` part reaches) is refused (`PD_VALUE_REBIND_REFUSAL`).
- **`makefilename` `set`.** The formats a box can hold are its creation format and those of the constant `set
  <format>` message boxes connected to it (`mkfn_formats`); with more than one, a cell holds the current format's
  index (`set` stores it) and every other message is a `QCond::BitsEq` chain over the formats, each format's own
  constant message or lookup table. Any other `set` (a run-time format) is `PD_MKFN_SET_RT_REFUSAL`.

Semantics, refusals and Pd citations: `control/symvals.rs` and `control/makefilename.rs`'s module docs. Probes:
the p198 rows of `tests/cases/vanobj.mk`; unit tests: `control/sendname_tests.rs`.

## 69. Written `text` in libpd / pdlang mode (docs/DESIGN-symbols.md step S3)

A text that a `text set` / `insert` / `delete` names, or whose `text define` can receive `clear` / `set` / `addline`
(`text::text_written`: an edge from a message box with such a message, or from any box that can send more than a
bang or a float), is run-time state on the same route as section 65. hvcc mode is unchanged (the class stays
refused); a plan with no written text is unchanged (no cell, no table).

- **Cells.** Per text, in the 4r queue cells, allocated when the generation first reaches one of its boxes
  (`text::TxCells`): the line count, a flag for the one overflow post, a shape index per line for `TEXT_LINE_CAP`
  (64 by default; `--text-line-cap=<n>`, `text::text_line_cap()`) lines, and `cap * W` atom cells (`W` the text's widest line shape; line `i`'s field `j` at `i * W + j`), each
  a float or a symbol's id (section 63). The cells start as the `-k` contents (every line terminated, at most `cap`
  lines). A text with line shapes of widths up to `W` costs `2 + cap * (W + 1)` words.
- **Line shapes.** A shape is a line's atom types and its terminator (`text::TxShape`). The plan's shapes per text
  are a fixpoint (`build_queue.rs` `bq_text_shapes`): probe generations of pass 0 start from the `-k` lines'
  shapes; every writer that makes a shape not yet in the set (an insert or a whole-line set of its message's
  types, a field write's old shape with fields replaced, a whole-line set keeping each old terminator) adds it, so
  a line a `text get` reads into a writer of the same or another text closes through the next round, until a round
  adds none. More than `TEXT_SHAPE_CAP` (64) shapes is `PD_TEXT_SHAPE_CAP_REFUSAL` at the `text define`.
- **Readers.** `text get` at a run-time line tests `f > -1 && f < count`, reads the line's shape index
  (`QE::CellAt`), sends the terminator (a constant, or a rodata table by shape) and dispatches (`QCond::BitsEq`)
  to one message per shape whose atoms are `QE::CellAt` reads; a constant field request reads the window of each
  shape (refused when some shape is too short). `text size`: the count, or a line's length by shape.
- **Writers.** A store is `QStmt::StoreAt` into the shape and atom cells at a run-time line. `text insert` moves
  lines `p .. count - 1` up one by an unrolled pass over the 63 line pairs (each a `QCond::NonZero` on `j > p && j
  <= count` and `W + 1` cell copies), `text delete` moves them down likewise, below 0 it sets the count to 0. `text
  set` replaces a line's atoms and shape (a table maps the old shape to the new one when the terminators differ),
  appends past the end, or writes fields of one shape dispatch. `text define`'s `clear` sets the count to 0; `set` /
  `addline` restore their constant atoms' lines (`;` / `,` symbols end them) and append them. A write that would make
  a 65th line does nothing and the first one posts (docs/DESIGN-compat.md "Static capacities").

Semantics, refusals and Pd citations: `control/text.rs`'s module doc. Probes: the p199 rows of
`tests/cases/vanobj.mk`; unit tests: `control/text3_tests.rs`.

## 70. Symbol separators in message boxes and the readers of a written `text` (docs/DESIGN-symbols.md step S4)

- **A message box's symbol atom `;` / `,`.** Pd 0.51+ saves a symbol atom `;` / `,` of a message box as `\\\;` /
  `\\\,`. `binbuf_text` (src/m_binbuf.c) reads it as ONE atom, the symbol `\;` (the third backslash escapes the
  separator, so no record ends), and `binbuf_restore` strips its backslash: the loaded box holds the symbol `;`,
  which a clicked box sends as an atom (a separator is only the file's `\;`). The front end keeps the raw token
  (`pdlex::lex` already reads it as one atom); `pdlex::restored` / `restore_raw` give an atom's loaded view, and
  `msg::pd_sep_symbol` names the raw tokens that are the symbols `;` / `,`. In libpd / pdlang mode
  `msg::split_msg_in` keeps such a token inside its message (hvcc's split of the raw text, `split_msg`, would cut
  it into a `\\` symbol and a separator) and `parse_msg_tokens` makes it `MAtom::Sym(";")`; the queue's message
  boxes (`qsim.rs` `send_msg_box`), its sender set (`build_queue.rs`) and the value re-bind check (`symvals.rs`)
  read boxes so. The atom then reaches every consumer as a constant symbol: `print` writes it `\;` as Pd's
  `atom_string` (a `;` selector unescaped, as `print_anything`), and `text define`'s `set` / `addline` end lines
  at it (`binbuf_restore`, section 69), so a written text is filled from a patch file. hvcc mode keeps hvcc's split
  (its output is unchanged); the static schedule keeps hvcc's split too, so a box holding one still goes to the
  queue. A `;` remote part whose receiver is the symbol `;` / `,` is refused.
- **`text search` over a written text.** `text_search_list` (src/x_text.c:1306-1480) over the cells: the line
  slots `0 .. 64` are unrolled; slot `k` runs when `k < count` (and inside `range`'s onset and range, as over a
  read-only text), loads its shape index (a constant cell) and dispatches on it; a shape whose field types fit the
  input atoms (a symbol compared by a relation other than `=` is refused, Pd posts) compares the slot's cells: a
  float by `QE::Bin` against the input (`=` passes when nonzero, the others when the failing relation is zero,
  `near` always), a constant symbol by its id, a run-time id by `Bin::Eq`. A matching slot is stored as the best
  line when there is none, else when the verdict of the first deciding key says so (section 66's
  `text_verdict`, with the best line's field read by `QE::CellAt` at its run-time index); a tie keeps the first.
  Every line of a written text is terminated, so the lines Pd walks are the text's lines.
- **`text get` with its field number / count from its inlets.** The two float inlets set two cells (as over a
  read-only text). A field number below 0 reads the whole line (section 69); otherwise, for an existing line, the
  count and field are Pd's `(int)` (`QE::PdIdx`, clamped past the widest shape), the request is sent only when the
  count is not negative and it fits the line's length (by shape; Pd posts otherwise, pdlang sends nothing without
  the post), as a chain on the count over `0 ..= W`, each a rodata table from (shape, first field) to the window's
  atom types and a dispatch to one message per window type whose atoms are the cells from the first field.
- **`text sequence` over a written text.** The state is four cells: the onset (`x_onset`, an atom index into the
  binbuf with each line's terminator counted; `2^30` for Pd's `0x7fffffff`), whether a `bang`'s loop goes on,
  `x_eaten` and `x_lastto` (a symbol id plus one, 0 for none). Each message first reads the line layout from the
  cells (each line's length by shape, its first atom's index as a running sum, the total), so a writer between two
  steps moves the lines under the onset as it does in Pd, a step starting mid-line included. A `bang` / list is
  one pass over the `cap` line slots (64 by default, `--text-line-cap`) in order, each slot's block running when the onset falls in it (a step moves the
  onset to a later line, a wait stops the pass); the block dispatches on the line's shape and on the field the
  onset is at, and each (shape, field) is one fixed-shape step as `seq_doit` computes it (a wait test on the
  `x_eaten` / `x_lastto` cells, the message from the cells). After the lines, an onset at or past the total sends the
  end bang and sets the no-onset value. `step` is the same pass that stops after its one step; `line n` stores the
  running sum for line `(int) n`, or no onset past the last line (Pd's error post is not made). `-g` sends to every
  `receive` name of the patch by comparing the target symbol's id (a line written at run time can name any); a
  line whose shape has two symbols in a row (a run-time selector) or ends in `,` is refused
  (`PD_TEXT_SEQ_WRITTEN_G_REFUSAL`). `auto`, `tempo`, `-t` and a sequence whose output reaches itself keep their
  refusals. `text tolist` stays refused (a list of run-time length: `PD_TEXT_WRITTEN_READER_REFUSAL`).

Probes: the p200 rows of `tests/cases/vanobj.mk`; unit tests: `control/text4_tests.rs`, `pdlex.rs`, `pdtree/escsep_tests.rs`.

## 71. Run-time table-name switches for the control readers in libpd / pdlang mode (docs/DESIGN-symbols.md step S5 part 2b)

A run-time symbol id into a table-name consumer, generalising the constant re-targeting of sections 57-60 to an id
the queue's domain analysis (section 67) bounds, as section 68's send-name switch does for a send name.

**Built: class (1), control readers.** `tabread`, `tabread4` and `tabwrite` take a `set <id>` (a `[set $1(` message
box fed a symbol: `makefilename`, a `[symbol]` box, a relay such as `t a`).

- **Candidates** (`pd_tab_set_names_rt`, prims.rs): the box's own table, then its constant `set NAME` tables (section
  57), then, when a `set $k` message box is wired to inlet 0, every declared table (`pd_declared_tables`) that the
  caller's filter accepts. The queue's filter (`QSim::pd_tab_names_q`, symvals.rs) accepts the tables whose symbol id
  lies in the analysed range of the box's `set` id (`MkKind::Name(0)` at the reader's node); a probe generation or a
  box that no site sends an id (its `set`s are constant, as when a `[symbol]` cell is fed constant messages) accepts
  every declared table. The static callers (`pd_mtab_init`, `pd_ctl_writes`) take every declared table for a
  `tabwrite`, so every table the switch can write is a run-time table.
- **Switch** (`QSim::pd_tab_set_rt`): the box's current-table cell is stored by an `If (QCond::BitsEq(id, k))` chain
  over the ids of the range, each case storing the index of that id's table; a message into inlet 0 then dispatches
  as section 57. A name in the range that no declared table binds gets an index past the real tables; a float there
  is Pd's `"%s: no such array"` (`pd_error`, src/d_array.c:811, :862, :931), a print line `error: NAME: no such
  array`, and nothing else (`QSim::pd_tab_unknown_q`); a `tabwrite` list `v i` still stores `x_ft1` first.
- **Refused.** An id range the analysis does not bound or wider than `MKFN_SET_CAP` (`PD_TAB_NAME_OPEN_REFUSAL`); a
  run-time symbol into the box any other way than `set` (`QUEUE_SYMID_REFUSAL`, as before); a `set` naming a table
  outside the range (a constant `set` mixed with the id source keeps `PD_TAB_SET_REFUSAL`); a candidate `array size`
  resizes (section 57).
- **The constant-only helper.** `pd_tab_set_names` keeps refusing a `$1` argument with "not one constant plain
  symbol"; the run-time callers (the control path, and the signal readers and writer of class (3) below) call the
  `_rt` variant. Pinned by `tabname_tests::a_signal_reader_keeps_its_refusal_for_a_run_time_set`.

Probes (the p204 rows of `tests/cases/vanobj.mk`): p204a `tabread`, b `tabread4` with an id
no table binds, c `tabwrite` read back, d a `t a` relay, e a constant `set` beside the id, f `tabwrite` list with an
unknown name, g ids from a `[symbol]` box, h one `set` box into `tabread` and `tabread4`; each inf dB with a
line-exact trace (including the `no such array` lines) in both pd modes. Unit tests: `control/tabname_tests.rs`.

**Built: class (2), the `array` subcommands' name inlet** (`array size` / `sum` / `get` / `max` / `min` / `set` /
`quantile` / `random`, section 60). A name reaches the inlet at run time when an object other than a message box is
wired to it (`makefilename`, a `[symbol]` box, a relay such as `t a`) or a message box holds `symbol $k`
(`pd_array_name_rt`).

- **Candidates** (`pd_array_names_rt`, `pd_array_specs_rt`, prims.rs): the box's own table, its constant `symbol NAME`
  tables, then, for a run-time name, every declared table the caller's filter accepts. `bq_tables` builds only the
  own and constant specs; the queue builds the rest on the box's first message (`QSim::pd_array_rt_init`, symvals.rs)
  with the filter "the table's symbol id lies in the analysed range of the name id" (`MkKind::Name(0)` at the box's
  node). A probe generation, or a box no site sends an id, accepts every declared table, and a table failing a
  candidate's checks (`pd_array_data`, the caps, `array get`'s range) is then left out because no id selects it;
  with a range every candidate in it is checked and a failure refuses the box. The static callers (`pd_ctl_writes`,
  `pd_mtab_init`) take every declared table for an `array set`, so each table it can write is a run-time table.
- **Switch** (`QSim::pd_array_name_rt_q`): a `symbol <id>` into the name inlet stores the current-table cell by an `If
  (QCond::BitsEq(id, k))` chain over the ids of the range (the cell is section 60's `arr_sel`); a `symbol NAME` stores
  NAME's index as before; a message into inlet 0 dispatches per table under a `BitsEq` branch.
- **Unknown names.** An id of the range that names no declared table gets a state past the tables
  (`ArrRt::unknown`). A message into inlet 0 there is Pd's `pd_error(x, "array: couldn't find named array '%s'")`
  (`array_client_getbuf`, src/x_array.c:285-300), a print line `error: array: couldn't find named array 'NAME'`, and
  nothing else (`QSim::pd_array_missing_q`): a range operation's or `array random`'s float stores its onset first,
  `array quantile`'s bang does nothing (no method), `array set` takes any list of floats (one line per list), a `seed`
  into `array random` still sets the state. Any other message there is refused naming the box.
- **Refused.** An id range the analysis does not bound or wider than `MKFN_SET_CAP` (`PD_ARRAY_NAME_OPEN_REFUSAL`); a
  message into the name inlet at run time that is not a `symbol` id or a constant `symbol NAME` of a candidate
  (`pd_array_name_q`); a message box there that is not a list of messages, a `symbol` with no or several arguments,
  any other message, a constant `symbol` naming no table (section 60's other refusals, unchanged); a candidate `array
  size` resizes (section 60). A box whose name comes from an object that can only send floats is refused when the
  queue lowers that message, not when the box is built.

Probes (the p205 rows of `tests/cases/vanobj.mk`): p205a `array size`, b `sum` with an onset, c
`get`, d `max` and `min` sharing the id, e `array set` read back by `array get` of each table, f `quantile`, g seeded
`random`, h ids from a `[symbol]` box through `t a`, i a constant `symbol` beside the ids, j two ids; a to g and i
include an id no table binds (the `couldn't find named array` line); each inf dB with a line-exact trace in both pd
modes. Unit tests: `control/arrname_tests.rs`. `vanilla-inv` is unchanged (the `array` objects were already lowered,
209 of 241).

**Built: class (3), the signal readers** `tabread~` and `tabread4~`. A run-time `set $k`
into their inlet 0 re-targets them, through the same candidate set and id analysis as the control readers.

- **Candidates and switch.** The box's selector cell (its `tabosc4~`-style cell, `QueuePlan::tabo_cells`) holds 0
  (its own table), `k + 1` (candidate `k`) or `names.len()` (an id no declared table binds). The candidate list is
  computed once in the control layer (`QSim::pd_sig_tab_names`, symvals.rs) with the same id-range filter as the
  control readers, and carried to codegen on `QueuePlan::tabsel_names` (per node, the
  ordered names, own at 0): a declared table whose symbol id lies outside the box's analysed range is not a
  candidate, so a run-time `set $k` does not refuse when another object writes such a table. The codegen builds the
  per-sample read alts (`TabSig::alts`, eval/tabsig.rs) from that one list (not a second `pd_tab_set_names_rt` call),
  so the selector indices and the alts line up; the queue's switch (`QSim::pd_sig_tab_set_rt`, symvals.rs) maps each
  id of the analysed range to its candidate's index by a `QCond::BitsEq` chain. A box with only constant `set`s has
  no id range to narrow by and keeps every declared table, as before.
- **Unknown names.** Unlike the control readers (which post `"%s: no such array"` on each float), Pd's signal readers
  post it once at the `set` (`arrayvec_set` -> `arrayvec_testvec`, src/d_array.c, when DSP is running) and then read 0
  (`tabread_tilde_perform` with `recover = 0` returns zeros). The switch therefore posts the error in the `set`
  branch and stores the sentinel index; the codegen's last `alts` entry (empty points) reads 0.
- **Refused.** An id range the analysis does not bound or wider than `MKFN_SET_CAP` (`PD_TAB_NAME_OPEN_REFUSAL`); a
  `set` that is not one constant plain symbol nor a run-time id (a `$1` fed a bang / number, several atoms); a
  candidate in the id range that a `tabwrite~` writes (a re-targeted reader over a written table is not built; a
  table outside the range does not matter); `pd_tab_set_names` (the constant-only helper) keeps its
  `set $k` refusal.

Probes (the p208 rows of `tests/cases/vanobj.mk`): p208a `tabread~`, b `tabread4~` with an
id no table binds, c a `t a` relay, d a `[symbol]` box, e a constant `set` beside the id, f a `[symbol]` box with an
unknown name, g candidates of different lengths, h one `set` box into `tabread~` and `tabread4~`; each inf dB with a
line-exact trace (including the `no such array` lines) in both pd modes. Unit tests: `control/tabsigname_tests.rs`.

**Left.**

- The `text` client's name inlet from an id: built in section 72.

**Built: class (3), the signal writer** `tabwrite~`. A run-time `set $k` into its inlet 0 re-targets it through the
same candidate list and switch as the signal readers.

- **Slots.** `tabw_alts` (eval/tabsig.rs) takes its candidates from the narrowed list the control layer computed
  (`QueuePlan::tabsel_names`), so each candidate's `PdTab` slot (build.rs, keyed `(writer, k + 1, PdTab)`)
  has the index the queue's switch stores and a declared table outside the id range is not a slot. A reader of a
  candidate table finds the writer's slot from the same narrowed list (`tabw_set_writer`).
- **Unknown names.** The `set` posts `error: NAME: no such array` once (`QSim::pd_sig_tab_set_rt`) and stores
  `names.len()`; `tabw_sample_sel` has no arm for it, so the writer records nothing, as Pd's writer with no array.
- **Every `set` stops the writer.** Pd's `arrayvec_set` sets `d_phase` to MAX_PHASE before it looks the name up, so a
  `set` after a `bang` stops the recording until the next `bang` / `start`. `QSim::send_sig_tabsel` stores the stop
  command with every `set` into a re-targeted `tabwrite~` (constant or run-time), and `tabw_sample_sel` stops every
  candidate slot on a tick's command before the selected slot applies it, so the slot left behind never resumes.
- **Refused, as for the constant `set`.** A candidate `array size` resizes; a candidate in the id range that another
  `tabwrite~`, a control `tabwrite` / `array` or a sender writes; a reader of a candidate that Pd runs after the
  writer; an open id range (`PD_TAB_NAME_OPEN_REFUSAL`). A declared table outside the id range stops mattering:
  a control `tabwrite` on such a table does not refuse the writer. hvcc mode keeps its `set` refusal
  (`corpus-errors.txt` row `tabw101_set`).

Probes (the p209 rows of `tests/cases/vanobj.mk`): p209a three tables from `makefilename`,
each read back by a `tabread~`, b a `t a` relay, c an id no table binds, d a `[symbol]` box, e `tabread4~` readers, f a
constant `set` beside the id (a `set` after the `bang`: the stop), g long tables with the `set` and the `bang` on
separate metros, h `start 5`; each inf dB with a line-exact trace in both pd modes. Unit tests:
`control/tabsigname_tests.rs` (the queue) and `src/control_lowering_tests.rs` `tabwsetrt` (the whole
lowering, and the open-range refusal).

**Narrowed candidates.** The signal reader's alts and the writer's slots take their candidates from one list,
computed once in the control layer, narrowed to the id range exactly as the control readers' `pd_tab_names_q` is
(`QSim::pd_sig_tab_names`, the shared `tab_name_range` helper), and carried to codegen on `QueuePlan::tabsel_names`; the
reader alts, the writer slots and `tabw_set_writer` all read that one list, so the queue's selector index and codegen's
candidate never diverge, and a declared table outside the box's id range does not refuse it when another object writes
or resizes it. A box with only constant `set`s keeps every declared table (no id range to narrow by). An in-range
candidate another `tabwrite~` writes, or that `array size` resizes, is still refused. Probes (the p210 rows of
`tests/cases/vanobj.mk`): p210a the writer with an out-of-range control `tabwrite`, b `tabread~` and c `tabread4~` likewise, d an
in-range control-written table (still lowered), e / f ids over a 4-wide range read and written, g an unbound id with
an out-of-range control `tabwrite`, h a `tabread4~`; each inf dB with a line-exact trace in both pd modes.

## 72. A `text` client's name inlet from a run-time symbol id in libpd / pdlang mode (docs/DESIGN-symbols.md step S5 part 2b)

Pd's `text get`, `size`, `tolist`, `search`, `set`, `insert`, `delete` and `sequence` have a rightmost inlet
(`symbolinlet_new`, src/x_text.c at f009fd8d) that stores the name of the text they act on; every operation looks the
text up first (`text_client_getbuf`, :658-672) and, finding no `text define` of that name, posts `text: couldn't find
text buffer 'NAME'` and does nothing more. The mechanism copies section 71's `array` name inlet.

- **Candidates** (`QSim::pd_text_rt_init`, once per client, `TxRt`): the box's own text first, then each `text define`
  whose name is in the id range the symbol-value analysis gives the inlet (`makefilename` or `[symbol]` ids; a probe
  generation, with no range, takes every `text define`), then each `symbol NAME` of a message box wired to the
  inlet. Names of the range that no `text define` binds are the unknown states, one each.
- **Switch** (`pd_text_name_q`): `symbol <id>` stores the state in the client's cell by a `BitsEq` chain over the range
  (the range's bound is recorded in the probe generation, `name_span`, and refused when open:
  `PD_TEXT_NAME_OPEN_REFUSAL`); `symbol NAME` stores NAME's state; any other message is refused
  (`PD_TEXT_NAME_INLET_REFUSAL`). Message boxes wired to the inlet whose messages are not all `symbol X` are refused
  when the box is checked (`pd_text_shape_refusal`), since the queue never sees a message nothing sends.
- **Dispatch** (`pd_text_rt_q`): a message into inlet 0 runs the client's existing lowering (`pd_text_named_q`) once per
  candidate under a `BitsEq` branch on the cell, with the box re-pointed at that text (`TextBox::with_name`); an
  unknown state prints `error: text: couldn't find text buffer 'NAME'`. The field inlets of `text get` / `set` /
  `insert` store their numbers whatever the name (they never read the buffer).
- **Written texts.** `text_written` is by name; a writer (`set`, `insert`, `delete`) whose name inlet is fed can name
  any text, so every `text define` of the patch is then written (cells, shape fixpoint). `tolist` and `sequence`
  stay refused over a written text, so a patch with a fed writer and a fed `tolist` is refused.
- **Not built.** `text sequence` (its state names one text): `PD_TEXT_NAME_INLET_REFUSAL`; the `-s` struct client and the
  pointer outlet (unchanged); an object with no outlets wired to the inlet (`print`; Pd cannot make the connection).
- **hvcc** keeps its refusal of the whole class; the hvcc-mode release irdiff over the default rows is 0 differing of 7126
  comparisons; libpd and pdlang differ only on the ten p206 probes (40 comparisons), which the base refuses.

Probes (the p206 rows of `tests/cases/vanobj.mk`): p206a `size`,
b `get`, c `tolist`, d `search`, e `set` read back by `get`, f `set` / `size` / `delete` of one id, g ids from a
`[symbol]` box through `t a`, h an id naming no text (Pd's `couldn't find text buffer` line), i a constant `symbol`
beside the ids, j `size` and `get` of one id; each inf dB with a line-exact trace in both pd modes. Unit tests:
`control/textname_tests.rs` (three fail on the parent commit with the old refusal). `vanilla-inv` and `tabsig-pd` pass
unchanged.

## 73. The fed-name ordering trap in the plan routing (docs/DESIGN-symbols.md step S5 part 2b)

A libpd / pdlang-mode patch may carry more than one fed-name feature at once: a run-time name switch
(`symvals::pd_name_switches`: a nameless `send` / `value`, a `;` target `$k`, an `array` or `text` client name inlet,
sections 68, 71, 72) together with a `text` client or a `makefilename` (section 67). Two things hold.

- **Routing.** `ControlPlan::build`'s pd-mode routing (`plan.rs`) tests one feature per branch; every branch ends in
  `tabw_queue_plan` (the run-time queue). The `pd_name_switches` fallthrough comes AFTER the `array` / `text` /
  `makefilename` branches, so a name-switch patch that also has one of those boxes runs that box's own shape refusal
  and its refusal names the box, not the switch. The queue path is unchanged; only the branch a combined patch takes,
  and so the refusal it reports, changes. (`build_queue` re-checks each box, so the routing order never changed which
  patches lower -- it is a guard for the next fed-name feature and for a correct refusal text.)
- **Interval analysis and a written text.** A `text insert` (or any `text` write) shifts the text's line slots: a
  dynamic-index `StoreAt` of the new line, then a plain `Store` / `Load` copy of the slots one place, with the line
  count cell incremented each tick. The plain copy reads one slot and writes another, and the count grows without
  bound, which drove Rule I's fixpoint (`range_facts`, section 41) into a widening oscillation that never settled, so
  the rule gave up and every `makefilename` input went open -- a bounded counter into a `makefilename` beside the
  written text was refused as an open input (`PD_MKFN_OPEN_REFUSAL`). A `StoreAt` span is wild in Rule I now
  (`range_wild_cells`, `range.rs`): a cell written at a dynamic index holds an unknown one of the span's values, so a
  load of it, and a plain copy that reads it, is TOP. The analysis then settles and the counter keeps its bound. This
  matches the rule's documented intent (a cell something other than `Store` writes is TOP) and leaves every other
  patch's IR unchanged (the release irdiff over the default rows is 0 differing in hvcc, libpd and pdlang mode).

Probes: the nine p207 rows of `tests/cases/vanobj.mk`, a counter-driven `makefilename`
naming a `send` / a `;` target / a nameless `value` / a `text` client's name inlet, each beside a constant-named
`text insert` / `set` / `size` / `delete`; each inf dB with a line-exact trace in both pd modes. Unit tests:
`control/nametrap_tests.rs` (a constant-named `text insert` beside a counter-driven `makefilename` lowers now and
fails on the parent commit with `PD_MKFN_OPEN_REFUSAL`; a run-time text name beside a written text lowers; an open
`makefilename` input is still refused; a name switch with a bad `text` client names the `text`). hvcc keeps every
fed-name feature refused.

## 74. Control `tabwrite` over a plain-named table in hvcc mode (poly shape B, step B1)

hvcc's `tabwrite` / `tabread` (libs/pd/tabwrite.pd, tabread.pd) write and read a `table` at run time. In hvcc mode the
queue now builds a patch whose control `tabwrite NAME` writes a table the top patch declares and whose `tabread NAME`
reads it back (the `hvctl-hq229*-hvcc` rows of `tests/cases/hvctl.mk`). The expansion splices both libs (`queue_tabwrite`,
`queue_tabread`); the written table's points live in queue cells (`bq_hv_mtab_init` fills `QSim::mtab_init`, the same
cells libpd / pdlang mode use, `QStmt::StoreAt` / `QE::CellAt`; no new variant). The primitives follow hvcc's C, not Pd:
`QSim::send_hv_tabwrite` sets the index cell only from a float `0 <= f < size` (`QCond::TabIn`; `size` is the length
for `HV_N_SIMD` 1, the build pdlang models), stores inlet 0's float at that index, and takes `set` of its own table as
a no-op; `QSim::send_hv_tabread` reads the cells when `mtab_init` holds the table (the index has already been clamped
by tabread.pd's `max 0` / `min`). Refused by name (`HV_TABWRITE_Q_REFUSAL`, `HV_TABWRITE_SET_REFUSAL`): an undeclared,
empty, `@hv_table`, unresolved-`$`-named table, a patch that also has `tabwrite~`, a `set` of another table (a table
written or read from another canvas than its declaration was refused until section 82). libpd /
pdlang mode IR is unchanged; the release irdiff over the default rows differs only on rows whose plan holds a control
`tabwrite` in hvcc mode. Unit tests: `control/hvtabq_tests.rs`.

## 75. The `$0-` table of an abstraction instance on the queue (poly shape B, step B2)

libs/pd/poly.pd keeps its voice state in `table $0-pitches $1` and writes and reads it with `tabwrite $0-pitches` /
`tabread $0-pitches` inside the one abstraction. The loader resolves `\$0` per abstraction instance (1001 for the root,
then one number per instance in parse order) and `\$1` from the instance's arguments, so by the time
`bq_hv_mtab_init` runs the table has a plain name (`1003-t`) and its boxes sit in the instance's own flattened canvas
(`node.index / SUB_BASE`, `pdparse`). The queue path of section 74 is therefore unchanged: the predicate is that the
`table` object, each `tabwrite` and each `tabread` of the name share one canvas (lifted in section 82), and each name
owns its cells (`QSim::mtab`, one range per name), so two instances of one abstraction get two independent tables, as
hvcc's `$0` does. A name keeps its refusal when a `$` is still in the name and for the shapes of section 74. Probes:
`crates/pdlang-control/testdata/hvtabqabs/`. Unit tests: `control/hvtabq_tests.rs`.

## 76. poly.pd re-measured: the two shapes left (poly shapes C and D)

Section 82 supersedes this section: shape C is lowered, and shape D does not reproduce once it is.

## 77. `tabplay~` in hvcc mode: Pd's class as an hvcc-mode vanilla row

hvcc builds `tabplay~` from libs/pd/tabplay~.pd (a `__switchcase set bang stop` dispatch, an onset path, a `slice 1 2`
length and `__tabread_stoppable~f`, whose outlet 2 is the done bang). pdlang does not rebuild those pieces: hvcc mode
lowers `tabplay~` as Pd's class, the way libpd and pdlang mode do (`q_tabplay_target`, `pd_tabplay`,
`tabplay_apply`), an hvcc-mode vanilla row judged against libpd (`docs/DESIGN-compat.md`, "hvcc-mode vanilla rows").
The differences from the pd modes are the table and the queue:

- The table is hvcc's own (`hv_table_of`, the tail of `hv_table`): a size-less `table`, and one message-driven `tabwrite~`
  that may write the table (the player then reads the writer's run-time slot).
- A patch with a message into `tabplay~` inlet 0 takes `hv_tabw_queue_plan` (`control/plan.rs`), whose edge check accepts
  such a message and the done outlet as a control edge (`tabplay_done_outlet`, any mode): the queue stores the command in
  the three cells of `QueuePlan::tabp_cells`, as in the pd modes. A `tabplay~` no message drives never plays: its done
  connections are dropped (`bmc_classify_edge`).


## 78. hvcc-mode `tabplay~`: tick-start delivery and the done clock

Pd runs a message due inside a 64-sample tick at the tick's start (measured: Pd plays from sample 1088 for a `metro`
due at 1104), while hvcc's queue delivers a message at its own sample. In a patch with a queue-driven `tabplay~` (a
`q_tabplay_target` node) hvcc mode follows Pd:

- `emit_queue_delivery` (`lower/queue_init.rs`) delivers the queue, at a tick's first sample, up to the tick's last
  sample, and `tabplay_apply` (`eval/tabsig.rs`) applies a pending command only at a tick start (`abi.rs` passes the
  tick flag). A patch with no queue-driven `tabplay~` keeps its delivery and IR (the hvcc irdiff differs only on patches
  with a `tabplay~` box).
- The done bang is a control event, as in Pd (`tabplay_tilde_tick`): `build_pd_tabpdone_kernel` pushes the done target
  with `hv_q_push` at the first sample of the tick after the play ends (`!q.pd`), and `abi.rs` calls the done kernels
  for an hvcc queue that has them. hvcc itself fires the bang inside `process()` from `__tabread_stoppable~f`, so
  the two differ by the sample offset of the message and of the done bang (`docs/DESIGN-compat.md` lists the measured
  dB per row).
- hvcc's pieces (`__tabread_stoppable~f`, `HvSignalTabread.c`, libs/pd/tabplay~.pd's control part) are not rebuilt:
  two earlier tries stopped on exactly that.

## 79. `tabreceive~` over a read-only table in libpd / pdlang mode

**Pd's rule** (pure-data f009fd8d `src/d_array.c`, `tabreceive_new` / `_perform` / `_set` / `_dsp`, `arrayvec_init`,
`dsparray_get_array`; the libpd.a disassembly of `tabreceive_perform` agrees on every width and on the order:
`n` and `maxindex` are signed ints, the count is `min(maxindex, n)` by a signed compare, each point is the f32 at the
start of an 8-byte `t_word`, then `n - maxindex` zeros when that is positive, and `n` zeros when the array is not
found). `tabreceive~ NAME` has one signal outlet and one inlet that takes only `set`. Once per DSP tick, with `n` the
tick's block length (64), it copies the first `min(points, 64)` points of the table to its output and writes zeros for
the rest of the tick, so the output at sample `j` of every tick is `table[j]` for `j` below the table's length and 0
after it: a 64-sample window of the table, repeated each tick. Only points 0..63 are ever read. One name per channel:
several names make a multichannel outlet; no argument is one channel with the empty name, which outputs zeros and posts
no error (the "no such array" post is guarded by the name being non-empty). A number where a name belongs posts
"expected symbolic array name, got number instead" and leaves the channel unset.

**Where the tick position comes from.** pdlang mode splits a tick at each due host message (section on the block loop),
so a loop index inside a run is not the sample's place in Pd's tick. The object reads the position from the tick
cell the pd modes already keep for the previous-block `r~` / `catch~` rings (`srblk_tick`, an i32 that
the sample loop increments, wrapping at 64, at the end of every sample whether or not anything reads it). A patch with a
`tabreceive~` and no previous-block ring allocates the cell too, and holds no ring; a patch with no `tabreceive~` keeps
its IR. The sample's start seeds the memo (`TABRECV_TICK_KEY`, the position as an f32 below 64) and
`Signal::TabRecv` reads it: a stateless leaf, `table[pos]` from the table's constant global when `pos` is below
`min(points, 64)` and 0 otherwise (a table of 64 points or more needs no select). A per-node state cell would drift in
a sample where nothing evaluates the node (a consumer that is skipped), and a loop index is wrong after a split; the
shared cell is advanced by the loop itself. No ctx layout cell is added to a patch that already keeps previous-block
rings, and none to a patch with no `tabreceive~`; with a `tabreceive~` and no ring the one added cell is `srblk_tick`
(the same name, 4 bytes in the hot block).

**Lowered** (libpd and pdlang mode; hvcc mode keeps its refusal, `tabreceive~` is an unknown object there): one name
naming a patch table (`#X array NAME SIZE` with its `#A` data, or `table NAME SIZE`, a `$0-` table of an abstraction
instance too) that nothing writes, as `eval/tabsig.rs` `table_of` resolves a read-only table for `tabread~`. The table
is the one Pd sizes and fills at load (the first points from `#A`, the rest 0; 100 points when the size is below 1).
Two or more `tabreceive~` of one table, and a `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` of it, coexist (read-only
readers do not interact). With no argument the box outputs 0.

**Refused**, each with a diagnostic that names `tabreceive~` and the reason, pinned in
`eval/tabreceive_tests.rs`, `control/tabreceive_tests.rs` and `src/control_lowering_tests.rs`: more than one
name; a name that is not a patch table (Pd posts "no such array"); a number for the name; a table anything writes (a
control `tabwrite`, an `array` box, `tabwrite~`, `tabsend~`, `soundfiler`, a message box or `send` that addresses the
table: the writer's own text; the one exception is the single `tabsend~` of section 80) or that
`array size` resizes (the length, and so the copy, changes); any connection into its inlet (a float, bang or list is a
Pd error; a `set` message box wired in re-targets it, which is not lowered; a signal cannot connect); a connection from an
outlet past the first; a `tabreceive~` in a signal sub-patch (an `inlet~` / `outlet~` canvas, `check_sig_subpatch`: its
place in the parent's DSP order is not modelled) or in a patch with a `block~` / `switch~` whose arguments reblock
(Pd's `n` is then not 64; the owner chain of a canvas is not recorded in the pd modes, so any reblocking box of the
patch counts). A `switch~` canvas is refused by the `switch~` lowering's own class list.

**Next step: `tabsend~ NAME`, built in section 80.** The claim that per-sample interleaving gives Pd's result for a
`tabreceive~` over a table a `tabsend~` writes, and only for it, is measured there against libpd.

## 80. `tabsend~` over a table only `tabreceive~` reads, in libpd / pdlang mode

**Pd's rule** (pure-data f009fd8d `src/d_array.c`, `tabsend_new` / `_perform` / `_dsp` / `_set`, `arrayvec_init`,
`dsparray_get_array`; the libpd.a disassembly of `tabsend_perform` agrees on every width and on the order: `n` and
`maxindex` are signed ints, the count is `min(maxindex, n)` by a signed compare, each input sample is the f32 at a
stride of 4 bytes, each point is written as the f32 at the start of an 8-byte `t_word`, and a sample is replaced by 0
when bit 29 of its bits equals bit 30, `PD_BIGORSMALL`: magnitude from 2^65 up or below 2^-63, and NaN or inf; the points
past the count are untouched). `tabsend~ NAME` has one signal inlet (`CLASS_MAINSIGNALIN`: a float into it is the scalar
the box writes when no signal is connected) and no outlet; its only method is `set`. Once per DSP tick, at the box's
place in Pd's DSP chain, with `n` the tick's block length (64), it copies `min(n, points)` samples of its input into
points 0..min(n, points)-1 of the table (the redraw is GUI only). One name per channel: several names make a multichannel
input; no argument is one channel with the empty name, which finds no array and writes nothing, with no error (the "no
such array" post is guarded by the name being non-empty); a number where a name belongs posts "expected symbolic array
name, got number instead" and leaves the channel unset.

**What a `tabreceive~` of that table sees** depends on Pd's DSP order: at sample `j` it reads `table[j]` for `j` below
`min(points, 64)` and 0 after. A sender that runs earlier in the tick's chain has stored this tick's sample `j`; one that
runs later has not, so the receiver sees the table as the previous tick left it (the table's `#A` data on the first
tick). Interleaving the two per sample is therefore exact for a `tabreceive~` reader and only for it: a `tabread~` /
`tabread4~` / `tabosc4~` / `tabplay~` or a control object reading that table would see all 64 new points from the tick's
first sample in Pd, which a per-sample body cannot show, so those readers stay refused over a sent table.

**How the DSP order is decided.** `delay::pd_dsp_order_tab` models d_ugen.c's sort (the sort list runs from the last
created object; each object with no signal connection in is a source and starts a depth-first walk; an object is
scheduled when its last signal connection in is walked; an outlet's connections are walked newest first), with the
table readers and `tabreceive~` known as sources. A `tabsend~` is a sink placed by the walk of its input's source, or a
source of its own (at its creation place) when its input is unconnected, which writes zeros. `eval/tabsig.rs`
`tabsend_runs_first` compares the positions of the sender and each receiver of its table in that order. Where the order is
not modelled (a signal edge from a class `pd_order_src` does not know as signal-only, a sub-patch or abstraction layout
`pd_dsp_order_nested` returns `None` for) or one of the two is not scheduled (a DSP loop), the pair is refused with a
diagnostic naming `tabsend~`, the receiver and the order. A `tabsend~` in a signal sub-patch (`check_sig_subpatch`) and
a patch with a reblocking `block~` / `switch~` (Pd's `n` is then not 64) are refused as for `tabreceive~`. The order is
asked per receiver, so one sender can run before one receiver of its table and after another.

**Lowered** (libpd and pdlang mode; hvcc mode keeps its refusal byte for byte, `tabsend~` is an unknown object there):
exactly one `tabsend~` with one name naming a patch table (`#X array NAME SIZE` with `#A` data, or `table NAME SIZE`, a
`$0-` table of an abstraction instance too: one ring per instance) that nothing else writes (no `tabwrite` /
`tabwrite~` / second `tabsend~` / `soundfiler` / `array` box / message or `send` addressing it / `array size` resize)
and that is read only by `tabreceive~` objects (none, one or several; with no reader the sender lowers and its writes
are unobservable, so nothing is emitted for it); a `tabsend~` with no argument (writes nothing, and writes no table); the
sender at either side of each receiver in DSP order; a table of fewer than 64 points (the receiver's zeros past the size)
and of more (points past 63 are never touched); a sender input of any signal expression, or none (zeros).
**Two feeds** of a receiver (`Signal::TabRecv`'s `TabFeed`): `Direct`, when the sender runs first, evaluates the sender's
input at the receiver's own sample (`eval_node` memoises it, so a shared input runs once) and stores it as the sender
does (0 for a `PD_BIGORSMALL` value); `Ring`, when the sender runs after, reads the point the sender stored at the same
place of the previous tick. In both the receiver keeps its place in the tick (`TABRECV_TICK_KEY`, the tick cell of
section 79) and outputs 0 from `min(points, 64)` on.

**The ring and its seed.** A `Ring` feed interns the sender in the previous-block ring table the pd modes use for `s~` /
`throw~` writers (`SendRecvPlan::tab_ring` -> `blocks`, the writer's input resolved with the other ring inputs): a
64-word `srblk<I>_buf` per sender, `ring[tick]` stored after each sample with the same `PD_BIGORSMALL` flush, and the
shared tick advanced. Unlike a `catch~` ring the ring is seeded at init with the table's first `min(points, 64)` points
(zero-padded; a 64-word constant global `pdlang_tabsend<I>_seed`, a `memcpy`), so a receiver that runs before the sender's
first store reads Pd's table as loaded. Each receiver's sample start loads `ring[tick]` into its own memo key
(`tabrecv_ring_key`), as a previous-block `r~` is loaded. Ctx cells added: none for a patch without a `tabsend~` (its IR
is unchanged), none for a pair whose sender runs first; one 64-word ring (the existing hot-block `srblk<I>_buf` class,
no new block-table entry) per sender some receiver precedes, plus the tick cell (`srblk_tick`) a `tabreceive~`
already adds; in the render ABI the ring is an internal global re-seeded at every call (docs/STATE-ABI.md).

**Refused**, each with a diagnostic that names `tabsend~` and the reason, pinned in `eval/tabsend_tests.rs`,
`control/tabsend_tests.rs` and `src/control_lowering_tests.rs`: more than one name; a name that is not a patch
table (Pd posts "no such array"); a number for the name; a second `tabsend~`, or any other writer or resize, of the same
table (two writers of one table are refused by design: their order within a tick is not modelled); a reader of the table
that is not a `tabreceive~` (`tabread~`, `tabread4~`, `tabosc4~`, `tabplay~` that name it or name no table, a message
box naming it, the control layer's `tabread` / `tabread4` / `array` readers by their own text) with the reason of the
previous section; any message into its inlet (a `set` re-targets it, a float is its scalar input); a connection into an
inlet past the first or out of it; a `tabsend~` in a signal sub-patch or a patch with a reblocking `block~` / `switch~`;
a pair whose DSP order is not modelled. `tabreceive~`'s refusal over a written table (section 79) stays for every
writer except the one `tabsend~`; a table with two `tabsend~`, or a `tabsend~` and another writer, is refused by the
receiver too with both named.

**Measured** (the p240 rows of `tests/cases/vanobj.mk`, on plibpd): 16 probes, each audible, inf dB vs
libpd and line-exact in its print trace in libpd and pdlang mode, both DSP orders in each of a table of 64, 16 and 200
points, the flush above 2^65 and below 2^-63, two receivers of one table, a sender nothing reads and a nameless one, a
`$0-` table in two abstractions of opposite order, `env~` and `snapshot~` readers, a host float into the sender's input
at a tick start, a sender with no input and a sender in a `pd` sub-patch. Pd's own render of the six table-size probes
shows the section 79 claim, to the precision of `osc~`'s cosine table (6.3e-7): with the receiver created before the
sender's source (the sender runs first) its output at sample `j` is the `osc~` sample `j`; with the receiver created
after it (the receiver runs first) it is the table's `#A` data in tick 0 and the `osc~` sample `j - 64` after, and in
both orders zero from `min(points, 64)` on in each tick. The unit tests add what the
probes cannot reach: a host message at sample 100 (and 37, 64, 1, 200) splits a tick in pdlang mode, and the sender's
stored sample, the receiver's place in the tick and the ring each stay at Pd's place, in both orders, at every host
buffer size. The vanilla census row `tabsend~ p145t` lowers (`tabsend~` over its `table p145t 64`, no reader):
in-scope lowered 215 of 241 in libpd and pdlang mode, hvcc mode unchanged.

## 81. `bag` in libpd / pdlang mode

**Pd's rule** (pure-data f009fd8d `src/x_midi.c:1152-1309`, `bag_new` / `bag_float` / `bag_bang` / `bag_clear` /
`bag_flush` / `bag_count` / `bag_unique`). A `bag` is a singly linked list of floats in insertion order with two inlets
(left: float, bang, messages; right: a `floatinlet` into `x_velo`, 0 at creation) and two outlets (0: float; 1: list,
used by `count` and by the duplicate bang). The creation argument is one optional symbol: `-u` sets `x_unique`, any other
symbol posts `bag <s>: unknown flag` and leaves it clear (a number cannot create the box). A float `f` on the left
inlet with `x_velo != 0` is appended at the END (under `x_unique`, if an element equals `f` it is not added and a bang
leaves outlet 1); with `x_velo == 0` the FIRST element equal to `f` is removed (nothing if there is none; the compare is
the C float `==`, so a NaN matches nothing and `-0` equals `0`). `bang` outputs every element, oldest first, one
`outlet_float` each, depth first (the whole downstream of an element runs before the next), the list kept; `clear`
empties it; `flush` is `bang` then `clear`; `count <f>` puts the number of elements equal to `f` on outlet 1; `unique
<f>` sets the flag to `f != 0` (duplicates already in stay). While `bang` outputs `x_reenter` is set, and `float` and
`clear` post `bag: sorry, unable to reenter` and do nothing. A list goes through `obj_list`: atom 1 is sent to the
right inlet (a float sets the velocity), then atom 0 to the float method, atoms past the second have no inlet and are
dropped; a bang, a list of two floats or any other selector into the right inlet is `inlet_wrong`'s `inlet: expected
'float' but got '<selector>'` error post, no state change.

**Lowered** (libpd and pdlang mode; hvcc mode keeps its refusal byte for byte, hvcc has no `bag`). `control/bag.rs`
(`QSim::pd_bag_q`, routed from `send_inner` and from `plan.rs`'s pd-mode queue route like `value` and `vu`) holds one
box's state in `4 + BAG_CAP` queue cells from its `cell_of` cell: the count `cnt`, the unique flag `uniq` (1 for
`-u`), the velocity `velo`, the overflow flag `posted`, then the elements `el` in insertion order, the first `cnt` live
(a removal moves the later ones down, so the list stays packed and order is the cell order). It uses the statements
the queue already has, no new `QStmt` / `QE` / `QCond`: `Load` / `Store` of a cell for the flags and the shifts,
`StoreAt` at index `cnt` for the append, and an unrolled pass over the `BAG_CAP` slots, each guarded by `i < cnt`, for
the searches: the duplicate search and `count` sum `(el[i] == f) * (i < cnt)`; the removal finds the first live match by
folding from the last slot down (`idx += match * (i - idx)`, `BAG_CAP` for none) and shifts slot `j + 1` onto slot `j`
for every `j >= idx`. `bang` is the unrolled output loop: slot `i` is `if i < cnt { emit outlet 0 (el[i]) }`, so the
queue's depth-first walk runs one element's whole downstream (the send is a `Call` in the shared program) before the
next, exactly as Pd; `flush` is the loop and a store of 0 into `cnt`. `emit` into outlet 1 is the duplicate bang and
`count`'s float. An outlet with no connection emits nothing. The flat program of one message into a bag (`bag_tests.rs`
`the_emitted_program_stays_small_per_message`, a patch with both outlets printed): a bang 129 statements, a `count`
162, a float 539 (the velocity test, the duplicate search at 5 per slot, the append, the removal at 7 per slot and 4 per
slot of shift).

**The cap** is `BAG_CAP = 32` elements where Pd's list is unbounded (every mode stays static). 32 is twice a
16-voice `poly`'s voices and more than a hand holds; it is 36 words of queue state per box, and a search costs 5 to 11
statements per slot, so 64 would put a float message at about 1000 statements per send site. An add on a full bag is
dropped and the first one of the box posts `bag: capacity 32 full: element dropped` (the `error` print label, as the
written `text`'s cap), later ones are silent. A removal frees a slot, so a later add fits. The deviation is a row of
`docs/DESIGN-compat.md`.

**Re-entry is refused, not reproduced.** Pd's guard depends on how far an output loop has got when the downstream
feeds back into the same bag, which a program built by one walk of the graph cannot follow: the program of a send is
generated once and shared by every place that sends the same message (`QStmt::Call`), so a rule that holds "inside this
bag's own output" would have to be a property of the caller. The walk keeps the set of bags whose output loop it is
inside; a float, list, `clear`, `flush` or `bang` that reaches one of them is refused by `PD_BAG_REENTER_REFUSAL`. The
flat pass 0 sees every path, so the refusal comes whether or not the shared program would have hidden the feedback. A
`count`, a `unique` and a float into the right inlet from the output are lowered (Pd allows them).

**Refused**, each naming `bag` and pinned in `control/bag_tests.rs`: a creation argument that is a number or more than
one atom (`PD_BAG_ARGS_REFUSAL`; a creation flag other than `-u` is Pd's plain bag, built without the `unknown flag`
post, rows `bgpf_b*` of `tests/cases/bagpipe.mk`); a message into the left inlet other than a bang, a float, a list of floats, `clear`, `flush`, `count <f>` or
`unique <f>` (`PD_BAG_MSG_REFUSAL`; a missing or non-float argument of `count` / `unique`, extra atoms after `clear` /
`flush`, a symbol); a symbol or selector into the right inlet (`PD_BAG_INLET1_REFUSAL`); the re-entry above. A bang or a
list into the right inlet is lowered as `inlet_wrong`'s post (the unit test; the `p245` probes keep Pd's console clean).

**Measured** (the p245 rows of `tests/cases/vanobj.mk`, on plibpd): 14 probes, each audible, inf dB vs libpd
and line-exact in its print trace in libpd and pdlang mode, every step from a `[metro 65]`: add then bang (the list is
kept), the first match removed and a miss, duplicates removed and counted one by one, `bag -u`, `count`, `flush`,
`clear`, `unique 1` mid-stream with duplicates already in, a bang feeding a `[delay]` and a `[pipe]`, lists (`x v`),
two bags in a chain, a fraction / negative velocity, `-0` equal to 0, and one element through a fan-out before the
next. The vanilla census row `bag` lowers in libpd and pdlang mode (in-scope lowered 221 of 241), refused in hvcc mode
with the text it had.

## 82. A control `tabwrite` / `tabread` of a table in another canvas, hvcc mode (poly shape C)

Section 76 read poly.pd's twelve `tabwrite` refusals as needing parent / child canvas ancestry on the control path. It
did not: the same-canvas test of `bq_hv_mtab_init` (the declaration, every `tabwrite` and every `tabread` of a name in
one `node.index / SUB_BASE`) was a safety predicate, and nothing in the cells depends on it. The loader resolves `\$0`
per abstraction instance (a sub-patch keeps its parent's) and `\$1` from the instance's arguments, so by the time the
queue is built a table has one plain name; the table's cells (`QSim::mtab`, one range per name), `queue_tabwrite`,
`queue_tabread` and `table_resolves` already key everything by that name.

**What hvcc does.** Five shapes were run in hvcc's native build (`HV_SIMD_NONE`) and in the emcc build on a host-fed
event list (`crates/pdlang-control/testdata/hvtabqabs/probes/hq230g_*`, README there); the two builds print the same trace
on every one, and each trace reads as one table by name: (a) `table tq 4` in the top patch with `tabwrite tq` and
`tabread tq` in a `pd sub`; (b) `table $0-t $1` in an abstraction's top canvas with the accesses in its `pd sub`;
(c) poly's nesting, `pd on` writing and `pd off` reading and writing back; (d) the top patch's `tq` written by an
abstraction `p230abs_wr tq`; (e) `tq` written in the top patch and read in a `pd sub`; plus two instances of (b), each
with its own table. No shape disagrees or errors in hvcc.

**The predicate.** `bq_hv_mtab_init` refuses a control `tabwrite` for the causes of section 74 (no table name or
more than one, undeclared, `@hv_table`, no points, a `$` left in the name, a patch with `tabwrite~`) and the `set` of
another table; the canvas of the box does not matter. A name declared twice is refused earlier, by `table_defs` ("a
second table of the same name", hvcc's own `hv2ir` verdict), which is what keeps a plain `table t` inside an abstraction
used twice refused. An `#X array` table needs no canvas either. `HV_TABWRITE_Q_REFUSAL`'s text does not ask for one
canvas. The cells and the expansion are unchanged.

**poly.pd.** With the predicate lifted, `queue-diag --all -fcompat=hvcc` of poly.pd spliced into test-poly.pd as the
user abstraction `polyx` lists nothing (`queue: OK`, 4892 flat statements, 573 shared, 20 procs; also with `polyx 64
1`). On the base the same command lists the twelve `tabwrite` refusals and then shape D's `@hv __if` size-or-loop
refusal on the `spigot` (node 8388663); that last refusal is listed only after `--all` removed the twelve refused
`tabwrite` boxes, and it does not reproduce once they lower, so shape D is not a limit of the queue as it stands.
The spliced abstraction also prints hvcc's trace on test-poly.pd (11 lines): pdlang native and wasm vs hvcc native and
emcc, line for line (`param_vectors --traces`).

**The `poly` box.** hvcc mode builds a `poly` box from hvcc's libs/pd/poly.pd, which the front end embeds verbatim
(`crates/pdlang-front/src/hvcc_poly.pd`, `pdtree.rs` `Expander::find`): a `poly.pd` in the file's dir or on `-I` is found
first, as in hvcc, and the pd modes never reach the fallback (`poly` is a vanilla class there, still refused). The
instance takes `$0` like any abstraction (76 of hvcc's counter, `HVCC_LIB_COST`, the same as when the box was a counted
library class). hvcc resolves a missing `$N` of the file's top canvas to its `@hv_arg` default (`NumVoices` 1,
`VoiceStealing` 0: `poly` is a one-voice `poly 1 0` in its top canvas) and a missing `$N` in a sub-patch, which has no
`@hv_arg`, to `0` (the voice-count `$1` of `NoteOn` / `NoteOff` / `Stop` / `Clear` is 0 for a bare `poly`, so it
prints nothing); `pdtree.rs` models this for a file whose `@hv_arg` lines are all in the top canvas, optional and of type
`int` (`hv_arg_defaults`), and refuses any other `@hv_arg` file as before. Gated by test_poly (the suite row `ctlvec-test-poly-hvcc`) and the
15 rows `hvctl-ppoly270_*-hvcc` of `tests/cases/hvctl.mk`, exact against hvcc's own C, native and wasm32.
Unit tests: `control/hvtabq_tests.rs` (one per shape (a)-(e), two instances across a sub-patch, a table declared twice),
`control/poly_tests.rs`.

## 83. `poly` in libpd / pdlang mode

**Pd's rule** (pure-data f009fd8d `src/x_midi.c:981-1139`, `poly_new` / `poly_float` / `poly_flushvoice` / `poly_stop` /
`poly_clear` / `poly_steal`; `poly_resize` is `:1101`). A `poly` has two inlets (left: float, `stop`, `clear`, `steal <f>`,
`resize <f>`; right: a `floatinlet` into `x_vel`, 0 at creation) and three outlets (left to right: the voice number,
1-based; the pitch; the velocity). Its state is `n` voices of (pitch, used, serial), one `x_serial` counter (0 at
creation, never reset) and the steal flag. The creation arguments are two optional floats (`A_DEFFLOAT`,
`m_class.c:1115-1127`): the voice count, truncated, below 1 it is 1 (`:1011`), and the steal flag `!= 0` (`:1017`). A
symbol among the first two makes the creation fail (`bad arguments for message 'poly' to object 'objectmaker'`), a third
argument is ignored; both probed in libpd (`poly x`, `poly 4 x`, `poly 3 foo
bar` fail, `poly 4 1 x` and `poly 4 1 7` create). A float `f` with `x_vel > 0` is a note on: of the vacant voices the one
with the smallest serial wins, the lowest index among equal serials (`:1047-1053`, a strict `<` from `0xffffffff`; a
never-used voice has serial 0); it outputs the velocity, the pitch (and stores it) and the voice number, in that order
(outlets fire right to left, `:1056-1058`), and only then marks the voice used with `serial = x_serial++`
(`:1059-1060`). With every voice used and the steal flag set, the used voice with the smallest serial is flushed
(`poly_flushvoice`: velocity 0, its old pitch, its number, then vacant with `serial = x_serial++`, `:1026-1033`) and
the note takes it, a second `x_serial++` (`:1063-1071`); with the flag clear nothing happens. With `x_vel <= 0` (a
negative velocity and a NaN too) the used voice holding the pitch `f` with the smallest serial is flushed (`:1073-1081`).
`stop` flushes every used voice in index order (`:1085-1092`), so each takes a new serial; `clear` makes every voice
vacant with serial 0 and prints nothing (`:1094-1099`). A list goes through `obj_list` (`m_obj.c:296-315`): atoms 1 on
are sent to the inlets first (atom 1 is the velocity), then atom 0 to the float method; a bang is an error post
(`pd_defaultbang`, no method), as any selector but `stop`, `clear`, `steal`, `resize`.

**Lowered** (libpd and pdlang mode; hvcc mode is untouched: the loader expands hvcc's `libs/pd/poly.pd` first, so the
control layer sees its body and never a `poly` box, `pdtree.rs` `Expander::find`). `control/poly.rs`
(`QSim::pd_poly_q`, routed from `send_inner` and from `plan.rs`'s pd-mode queue route like `bag`) holds a box's state in
`8 + 3 * n` cells from its `cell_of` cell: the steal flag, the velocity, the serial counter, the once-posted flag, four
cells for the searches' results (the smallest serial and its voice number among the vacant voices and among the used
ones), then the voices' pitches, used flags and serials as three arrays of `n` cells. The voice count is a creation
constant, so every search is unrolled over `n` (not over the cap) and no cell holds it. It uses the statements the queue
already has (`Load`, `Store`, `If`, `StoreAt`, `QE::CellAt`, no new variant): a note on resets the four search cells and
walks the voices in index order, `if used { if serial < on_best { on_best = serial; on_idx = i + 1 } } else { ...
off ... }` (the strict `<` and the walk order give Pd's tie to the lowest index); the voice a note takes is then a
run-time value (`off_idx`, or `on_idx` for a steal), so the three outputs are emitted once, with `StoreAt` writing the
pitch, the used flag and the next serial at index `idx - 1`, and a flush reads the old pitch with `CellAt`. A note off
walks the voices with the guard `used * (pitch == f)`. `stop` is one flush per voice, guarded by its used flag (the
three emits of each flush carry the outlets' whole downstream, so `stop` is the part of the program that grows with
`n`). The stores come after the emits, as in Pd's code; nothing can observe the order because a message that reaches the
box again is refused (below). The flat program of one message into a 16-voice poly with its three outlets printed
(`poly_tests.rs` `the_emitted_program_stays_small_per_message`): a float 449 statements, `stop` 176, `clear` 32.

**The serial counter** is the queue's f32 cell: it counts exactly to 2^24 = 16,777,216 (a note on takes one serial, a
flush one, a steal two). From there `x + 1 == x`: the counter stops advancing, so every voice stamped after that has the
same serial and the lowest index among the vacant (or among the used) wins, where Pd's unsigned long keeps counting. The
first float into the box after that posts once `error: poly: serial counter past 2^24: voice order approximate`. At 100
notes a second with their offs that is about 23 hours of continuous playing; no gated row comes near it. Pd's own bound
is 2^32 (the searches compare `unsigned int`, `:1040`, `:1049`).

**The cap** is `POLY_CAP = 16` voices where Pd's count is unbounded (every mode stays static). A larger count is a
creation constant, so it is refused when the plan is built (`PD_POLY_CAP_REFUSAL`) and no run-time overflow exists. 16
holds the voices of a synth patch (hvcc's own test is 8, Pd's help 4); the searches cost about 14 statements per voice
for a note on and 12 for a note off, and `stop` carries `n` copies of the three outlets' downstream, so 32 would double
all of it; 56 cells of state at 16 voices. The deviation is the `poly-cap` row of `docs/DESIGN-compat.md`.

**Re-entry is refused, not reproduced.** Pd has no guard on a message that comes back from an outlet while the box is
mid-output (a flush's outputs fire before the voice is marked vacant, a note's before it is marked used), so the
message sees state half updated. The program of a send is generated once and shared (`QStmt::Call`), so it cannot
follow a path that depends on how far an output has got. The walk keeps the set of polys whose outputs it is inside;
any message that reaches one of them (a float, a list, `stop`, `clear`, `steal`, a velocity into the right inlet) is
refused by `PD_POLY_REENTER_REFUSAL`. A float of the same shape into the same inlet is caught first by the queue's own
synchronous-loop check (the loop or depth cause of section 86, naming the poly); the unit tests accept either text for that case and pin
the by-name one for every other path.

**Refused**, each naming `poly` and pinned in `control/poly_tests.rs`: a voice count past 16 (`PD_POLY_CAP_REFUSAL`); a
creation argument among the first two that is not a float (`PD_POLY_ARGS_REFUSAL`; Pd cannot create the box); `resize`
(`PD_POLY_RESIZE_REFUSAL`, a run-time change of the voice count); a message into the left inlet other than a float, a
list of floats, `stop`, `clear` or `steal <f>` (`PD_POLY_MSG_REFUSAL`; a symbol, a missing or non-float
`steal` argument, extra atoms after `stop` / `clear`, a list whose second atom is not a float); a symbol or selector
into the right inlet (`PD_POLY_INLET1_REFUSAL`); the re-entry above. A bang or a list of floats into the right inlet is
lowered as `inlet_wrong`'s post (as `bag`; the unit test, the `p275` probes keep Pd's console clean). A bang into the
left inlet is lowered as Pd's post `poly: no method for 'bang'` (`poly` has no bang, list or anything method, so
`pd_defaultbang` falls to `pd_defaultanything`, src/m_class.c), the queue's `error` print, with nothing changed or
sent (`tests/cases/nomethod.mk` `pnm_poly`, at load and from a `del`).

**Measured.** The p275 rows of `tests/cases/vanobj.mk` (on plibpd): 14 probes, each audible, inf dB vs libpd
and line-exact in its print trace in libpd and pdlang mode, every step from a `[metro 65]`: notes into `poly 4` below the
cap, `poly 2 1` stealing, `poly 2 0` full, the same pitch twice and an off taking the older, an off for a pitch not held,
`stop`, `clear`, `steal` mid-stream, bare `poly`, a list `x v`, the right inlet's velocity (fraction, negative), a
truncated count and a third creation argument, a fan-out of each outlet, and `makenote` into a stealing `poly`.
`poly_tests.rs` also runs 60-message random streams on 1, 3, 5, 7 and 16 voices against a model of `poly_float` written
from the source above. The 16 `ppoly270_*_x` rows, run through `tests/tools/plibpd.py`: 14 are line-exact vs Pd
in both pd modes, `poly 64` is refused by name (the cap), the host-fed row prints Pd's lines at other host times.
Against hvcc, Pd's traces differ on five of the 16 rows, from two causes recorded in `docs/DESIGN-compat.md` (hvcc mode
keeps hvcc's behaviour): `stop` stamps each flushed voice with a new serial in Pd and, as measured, not in hvcc, and
a bare `poly` has one voice in Pd and none in hvcc.

## 84. Creation time units of `delay` / `metro` / `timer` in libpd / pdlang mode

**Pd's rule** (pure-data f009fd8d). `delay_new` / `metro_new` take `(time, tempo, unit)` and `timer_new` takes `(tempo,
unit)` (`src/x_time.c:113-128`, `:196-210`, `:383-394`); when the tempo is not 0 they call `parsetimeunits`
(`:17-56`) and `clock_setunit`. `parsetimeunits(amount, name)`: an `amount <= 0` is 1; a name starting `per` divides
(`permillisecond`, `permsec`: `1/amount` ms; `persec*`: `1000/amount`; `permin*`: `60000/amount`; `persam*`: samples), a
plain one multiplies (`millisecond`, `msec`: `amount`; `sec*`: `1000 * amount`; `min*`: `60000 * amount`; `sam*`:
samples); anything else, the empty name and `ms` included, posts an error and uses 1 ms. The quotient or product is
a double stored in a `t_float` (binary32). A tempo of 0 reads no unit at all (`delay 100 0 sec` is 100 ms). The unit
enters the clock in `clock_delay` (`src/m_sched.c:113-122`): the Pd time of the firing is `pd_systime + c_unit *
delaytime`, `c_unit = (double) unit * TIMEUNITPERMSEC` (14112 per ms, `m_sched.c:21`); `clock_setunit` (`:124-144`) is
a no-op while the unit does not change, so `1 msec` is exactly the base. The delay's right inlet, a float or bang into
a `delay` and `metro`'s re-arm (`metro_tick`, `x_time.c:159-164`) all use the unit. `timer`'s reading is
`(pd_systime - x_settime) / (TIMEUNITPERMSEC * unit)` in double (`clock_gettimesincewithunits`, `m_sched.c:162-171`),
output as a float. `pipe` has no unit.

**Lowered** (libpd and pdlang mode, `patch.compat.follows_pd()`; hvcc mode reads no unit and keeps every refusal text).
The unit `u` (an f32, `pd_creation_unit` in `plan.rs`: 1.0 when the tempo is missing or 0, for `msec` with amount 1
and for a missing or unknown unit name, `ms` among them) is carried with each clock next to its ms, so a clock without a unit keeps its
code and its IR (`u == 1.0` is `pd_time` bit for bit: `(1.0 * 14112) * ms`):

- the static schedule: `Dispatch::unit` (sim.rs `DelSt::unit`, from `del_args` in msg.rs), read by `pd_order` through
  `pd_time_u(parent, ms, unit) = parent + ((double) unit * 14112) * (double) max(ms, 0)`, Pd's multiplication order;
  in pdlang mode `rt.rs` makes the dispatch's clock units a compile-time constant (`sclock_units_u`);
- the timed path (`timed.rs`): `TDelay::unit`, the same `pd_time_u`; the symbolic timestamp holds `unit * ms` rounded to
  its f32 (the pd modes order by the Pd time, the timestamp is the hvcc one);
- the run-time queue: a `delay` / `del` with a unit is built from delay.pd's text with `__delay \$1 <unit>`
  (`queue_libs.rs`), a `metro` from `pd_metro_text(ms, unit)` (the same second argument), a `timer` from
  `__pd_timer <unit>`; the creation tempo and unit are removed from the node the template sees. `QDelay::unit`
  (`build_queue.rs`) and `QueuePlan::timer_units` hold them. The reference machine (`QMachine`) schedules at `pd_time_u`
  and the IR (`queue_gen.rs`) multiplies the delay word's f64 by the constant `unit * 14112` (a per-delay constant; the
  IR of a clock with `unit == 1.0` is unchanged); a timer's divisor is the constant `14112 * unit`;
- the periods: a constant period or right-inlet value is refused by `QUEUE_PERIOD_REFUSAL` when `unit * ms * 192 >=
  2^32`, as the existing bound reads ms.

**pdlang mode** (the sample clock, `sclock_units_u` in `queue.rs`, `qt_units_u` in `queue_init.rs`): the clock counts
`2^-16` of Pd's unit and the delay's ms enter as an f32 with at most 21 fraction bits, exactly (`sclock_units`). A unit
does not fit that conversion, so a clock with a unit converts the exact product `x * unit` (an f32 times an f32 is
exact in f64) to `floor(x * unit * (14112 << 16) + 0.5)` in f64, saturated to i64 (`llvm.fptosi.sat`), the IR doing
the same operations in the same order. The result is Pd's time rounded to the nearest `2^-16` unit: exact for `sec` and
`min` of a dyadic value and within half a clock unit (1/925 of a sample at 48 kHz) of libpd's f64 time otherwise
(`delay 0.3 1 sec`: f32 0.3 times 1000). No probed row differs from libpd (p276: inf dB and line-exact in both modes),
so there is no `docs/DESIGN-compat.md` row. A timer's reading is `(double) d / (ms_unit * unit)` as an f32 (`sclock_timer_ms_u`).

**Bounds**: the queue's pending-message proofs that read a delay's ms (`bounds.rs` rule T windows, `rule_t.rs`, `t4.rs`,
`pipebound.rs`) assume plain ms; a clock with a unit among their delays is not proven and the patch is refused with the
bound refusal, never assumed. The proofs that count messages per dispatch (a metro's `clear` then schedule) are
independent of the time and hold; the p276 metro rows build.

**Refused, with the base's texts**: a sample unit (`samp`, `persamp`, `samples`: it depends on the run-time sample
rate) (`PD_CLOCK_UNIT_REFUSAL`); a symbol tempo or a float unit (Pd's bad arguments); more than three arguments; a
`tempo` message into any clock (`PD_TEMPO_METHOD_REFUSAL`, it rescales a pending timeout). A `timer` or `delay`
whose tempo is 0 accepts any unit name, as Pd reads none (`timer 0` is accepted: hvcc mode still refuses it).
A nonzero tempo with no unit (`delay 10 2`, `timer 5`) or with an unknown name (`delay 10 2 foo`, `metro 10 2
perpersec`, and `ms`: Pd knows `msec`, so `delay 10 2 ms`, `metro 10 2 ms` and `timer 2 ms` are unknown too) is
`parsetimeunits`' fail branch: Pd posts `tempo setting needs time unit ...` or `<name>: unknown time unit` and sets
the unit to 1 ms. pdlang builds that plain-ms clock, static and run-time, without the post (`tests/cases/tempo.mk`,
`tests/cases/msunit.mk`, `trace-except`).

**Measured.** The p276 rows of `tests/cases/vanobj.mk` (on plibpd, 536 of 536 in both pd modes): 16 probes,
each audible, inf dB vs libpd and line-exact in its print trace in libpd and pdlang mode: `delay 0.25 1 sec`, `delay
0.005 1 min`, `delay 1 4 persec`, `delay 1 120 permin`, `delay 2 100 msec`, `delay 100 0 sec`, `delay 0.1 -3 sec`, a
right-inlet value in the unit, `delay 0.3 1 sec`, `metro 0.05 1 sec` and `metro 1 0.1 permsec` stepped through a counter,
`timer 100 msec` / `timer 1 sec` with the bang and bang2 inlets, two clocks of different units in the same tick order,
and two static-schedule rows. `pdctlfix_tests.rs` pins the accepted and the still-refused lists and the static,
queue, metro and timer paths. The p277 rows (548 of 548 in both pd modes): 12 probes with the
clock started by a host message (`.events.txt` at block starts), each inf dB and line-exact in libpd and pdlang mode: a host
float and a bang into a `delay`'s left inlet (`sec`, `min`), the right inlet then a bang (`persec`), a re-arm by a second bang
and by a second float (`msec`), `stop` before the firing, a host float 1 / 0 / 3 into a `metro` (`sec`) and its right inlet
changing the period (`sec`, `msec`), a `timer`'s left and right bangs (`msec`, `persec`), and a row with no print.

## 85. `list prepend <atoms>` in libpd / pdlang mode (the clone router's prerequisite)

**Pd's rule** (pure-data f009fd8d, `src/x_list.c:278-330`). `list_prepend_new` stores its creation atoms (floats and
symbols, any number) as the initial list; the right inlet replaces that list with the message it gets (a bang empties
it); a message into the left inlet sends stored ++ message from the outlet as one list (`list_prepend_list`, and
`list_prepend_anything` for a selector, which becomes the first atom of the message part).

**What lowers.** hvcc's `libs/pd/list.pd` passes only `$1` to `__list`, so hvcc mode drops the creation atoms and refuses
them (its text is unchanged). In the pd modes `expansion_mode` (`expand.rs`) gives a `list prepend` with creation atoms
the same template with the atoms after the type on the `@hv __list` node (`list_tmpl`); so do `list append <atoms>`
and `list store <atoms>` (`list_store_new`), and `list split` gets its split point there (section 88). Both paths read
the atoms as the node's initial stored list
(`list_initial`, `prims.rs`; no atom is `cList_init`'s lone bang, which `list_combine` treats as empty):

- The static schedule (`sim.rs` `list_msg`) starts `self.lists` from them. Everything else is the code that already ran
  for hvcc's `__list` (`list_untrim(list_combine(stored, list_trim(msg)))`), which equals Pd's output for the seven shapes
  of p279a (a list, a float, a bang, `symbol hi`, `foo 2`, `1 foo 2`, `foo`). A `list store <atoms>` runs the store
  code hvcc's `__list` already had (`Sim::list_store`) from them: a bang outputs them, a list is output ahead of them,
  `append` / `prepend` / inlet 1 change them, as Pd's `list_store_list` / `list_store_append` do (float and symbol
  atoms; `tests/cases/listbang.mk`'s `plb_c_store`, `plb_d_storesym`, `plb_g_storedel`, line-exact vs libpd).
- The run-time queue (`qsim.rs` `pd_list_q`, pd modes; the other types: section 88) emits stored ++ message from the left
  inlet. A message's atom kinds are static, so trim, combine and untrim are decided at compile time and only the atom
  values (a host float) stay run-time locals; the stored list is a compile-time value (or, with a right inlet set at
  run time, cells of a fixed shape: section 96), so there is no new `QStmt` / `QE`.
  A symbol or selector message prints as libpd prints it (`list a b hi`, `symbol hi`, `list foo 2`). The right inlet
  needs no wiring: an unconnected one keeps the creation atoms, which is the clone router's use. `list store`, with
  creation atoms or without, keeps its queue refusal (`` `@hv __list` (node N): is not lowered by the run-time control
  queue (inside `list`, node M) ``), and so does every `__list` type in hvcc mode.

**The queue's right-inlet rule.** When every message into the right inlet is a constant (floats, symbols, a bang) from
a message box that only `loadbang`s (through `trigger`s, which keep no state and branch on nothing) feed, the stored
list stays a compile-time value, replaced by each such message as the init target (every `loadbang`, generated first,
once, in execution order) is generated. Any other feed (a host float or message, a delayed message, a computed value)
keeps the list in queue cells, in its creation atoms' shape (section 96). `list append` and `list split` share the rule.

**Shapes the lowering cannot match**: none was found. The seven shapes over one, two, no and symbol creation atoms match
libpd line for line, and so do a host float (`7 5`, `7 -2.5`; with no atom, the float alone), the right inlet set by a
list, a symbol and a bang, and a `stop` creation atom (a symbol like any other here).

**Measured.** The p279 rows of `tests/cases/vanobj.mk` (on plibpd, 563 of 563 in both pd modes, 548 before):
15 probes (p279), each audible, inf dB vs libpd and line-exact in its print trace in libpd and pdlang mode:

| Row | Feeds | Result |
|---|---|---|
| p279a_one | `list prepend 7`, the seven shapes from the host (`[r go<k>]` -> message box) | 7 of 7 |
| p279b_two | `list prepend 7 8`, the seven shapes from the host | 7 of 7 |
| p279c_syms | `list prepend a b`, the seven shapes from the host | 7 of 7 |
| p279d_noatom | `list prepend`, the seven shapes from the host | 7 of 7 |
| p279e_right | `list prepend 1`, the right inlet set by `loadbang -> [7 8(`, the seven shapes from the host | 7 of 7 |
| p279f_loadbang | `list prepend 7`, the seven shapes from one loadbang (the static schedule) | 7 of 7 |
| p279g_float | `list prepend 7`, a host float (5, 1.5, -2) with no message box | 3 of 3 |
| p279h_manual | the clone router by hand: `route all` / `t a a a` / `route 0 1 2`, three `p278_c <n>` instances, `list prepend <n>` after each; go1 .. go7 and `all 4` | 7 of 7 |
| p279i_loadbang_q | p279f's shapes with the idle `[r pin]` (the queue's init target) | 7 of 7 |
| p279j_stopatom | `list prepend stop 1`, the seven shapes from the host | 7 of 7 |
| p279k_float_noatom | `list prepend`, a host float (5, 1.5, -2) | 3 of 3 |
| p279l_right_static | `loadbang -> t b b`: `[7 8(` into the right inlet, then `[3 4(` into the left (static) | 1 of 1 |
| p279m_right_init_q | the same with the idle `[r pin]` and the seven host shapes after it | 8 of 8 |
| p279n_right_symbol | right inlet set by `[symbol q(`, the seven host shapes | 7 of 7 |
| p279o_right_bang | right inlet set by `[bang(` (the stored list is empty), the seven host shapes | 7 of 7 |

`listprep_cl0_tests.rs` pins the static and queue lines of the four object forms, the host float, the init-target right
inlet, the right-inlet refusals (host float, host message box, delayed message, the left inlet used first), the
unchanged hvcc-mode texts and the other `__list` types' queue refusal in hvcc mode. p279h also
measures that a host-fed `route all`, `t a a a` and `route 0 1 2` lower and run (design of `clone`, `docs/DESIGN-clone.md`
3.1).

## 86. The run-time control queue's size and loop refusals, by cause

**The causes.** Each size or loop limit of the queue has its own text (`host.rs`), raised at the box
that tripped it, with its limit's number (`qsize_causes_tests.rs` checks each number against the constant):

| Cause | Constant (limit) | Raised in | Text (after `control: `box` (node N): `) |
|---|---|---|---|
| fully expanded program | `QUEUE_FLAT_STMTS_REFUSAL` (`MAX_QUEUE_FLAT_STMTS` 1 000 000) | `QSim::push`, named by `send_plain_err` at the innermost box | the run-time control queue's fully expanded dispatch program would need more than 1000000 statements here |
| emitted program | `QUEUE_STMTS_REFUSAL` (`MAX_QUEUE_STMTS` 50 000) | `share_plan` (flat and shared) | ... would need more than 50000 statements (N [after sharing repeated bodies]; the largest ...): names the largest dispatch target's delay box, or the box of the largest shared body |
| dispatch targets | `QUEUE_TARGETS_REFUSAL` (`MAX_QUEUE_TARGETS` 1024) | `QSim::target` (delays), the host / `env~` / `snapshot~` / `threshold~` / `tabplay~` / `bang~` target builders, `ext_q.rs` (external clocks) | the run-time control queue would need more than 1024 dispatch targets (one per delay and message shape, host receiver and float count, env~ / snapshot~ / threshold~ / tabplay~ / bang~ outlet and external clock); a host receiver reads `host receiver `NAME`: ...` |
| a loop that is not a bounded tail loop | `QUEUE_LOOP_REFUSAL` | `QSim::send_loop` (a recursion before the last step, or into an enclosing loop's header); the memoised pass meeting a send still being built | a synchronous message loop through this box on the run-time control queue that is not a bounded tail loop (it re-enters this box before its last step, or re-enters an enclosing loop) |
| nesting depth | `QUEUE_DEPTH_REFUSAL` (`MAX_DEPTH` 256, `sim.rs`) | `QSim::send_inner` (`depth_refusal`) | the run-time control queue's message chain is nested more than 256 boxes deep here: a synchronous message loop through `X` (node N), entered K times, that the queue cannot bound -- or, when no box repeats on the chain: a very long chain of boxes, or a synchronous message loop the queue cannot bound |
| library expansion | `QUEUE_EXPAND_REFUSAL` (`MAX_EXPAND_ROUNDS` 10 000, `queue_libs.rs`) | `expand_queue` | the run-time control queue expands more than 10000 library and value boxes (a self-expanding abstraction?) |

`depth_refusal` reads the send path from `QSim::active` (every send on a real build is a loop-header candidate) and names
the box entered most often, as the user's object (`SynOrigin`). The memoised pass's own re-entry check (`send_inner`'s
busy key) is reached only once the flat pass ended the same recursion, which a run-time counter never lets it do
(`qsize_causes_tests.rs`, `a_loop_that_recurses_before_its_last_step_...`, measures the depth cause with the loop path
off), so it shares the loop text. `dev queue-diag` prints the new texts unchanged.

**The three PatchLibrary reproducers** (release builds, `dev queue-diag -fcompat=<mode>`; the `_Lich_Polysequencer` copy
has line 1453 `s time x2` edited to `s time`). Every one of the nine (patch, mode) refusals is the DEPTH cause: no
size limit is near (the flat program at the trip holds 495 to 76 168 statements of 1 000 000; at most a few dozen
targets of 256). The program does not grow wide; a synchronous message loop is unrolled, one copy of its body per
nesting level, until the chain is 256 boxes deep. Raising the size caps cannot help, and raising `MAX_DEPTH` only
unrolls further (each header candidate on the path re-runs its attempt as the chain deepens: 257 to 1028 failed
attempts per compile here), which is the minutes-long compile seen with the caps raised x10.

| Patch, mode | Refused at | Loop (entered, flat statements at the trip) | base / branch wall s |
|---|---|---|---|
| `PolySequer` (edited) libpd, pdlang | `>` inside `i` (84) | `until` (83), 37 times, 76 168 | 1.17 / 1.18 |
| same, hvcc | `@hv __floor` inside `random` (70) | `until` (67), 36 times, 9 431 | 0.55 / 0.55 |
| `ChiptuneGroovebox_v2` libpd, pdlang | `+` (6291465) | `f` (6291458), 43 times, 31 094 | 0.44 / 0.45 |
| same, hvcc | `+` (6291465) | `f` (6291458), 29 times, 14 929 | 0.11 / 0.11 |
| `laserdave-karl` libpd, pdlang | `@hv __var` inside `f` (1048590) | `f` (1048590), 79 times, 660 | 0.014 / 0.014 |
| same, hvcc | `@hv __switchcase` inside `sel` (1048619) | `f` (1048590), 20 times, 495 | 0.015 / 0.015 |

Wall seconds are the minimum of 5 interleaved runs per binary; the branch adds no time. In Pd every one of these loops
ends after a few rounds. The queue's loop path (`QSim::send_loop`) can turn a synchronous loop whose count is a run-time
value into a `QStmt::Loop` (poly's counting loop), but only through a WIDENING retry after rolling the simulator back,
and `loop_rollback` refuses when the first, unrolled attempt allocated anything. Instrumenting the attempts (a counter
per header, printed at the trip) shows why each
loop stays unrolled:

- **`PolySequer`** (three copies of one shape): `[t b b]` sends `0` into an `[i]` counter, then `8` into `[until]`;
  `until` bangs `[i]` x `[+ 1]` -> `[t b f]` -> `[random 2]` -> `tabwrite stepSeq_0N` at index i. The count is a constant,
  but `until.pd`'s counter `[f 0]` is read as a run-time cell, so every counter value is a run-time value, the loop's
  end test never folds and the recursion unrolls. The widening is refused: the first attempt allocated `random`'s seed cell and the table of the `tabwrite`
  (`rand_cells` 2 / 1, `mtabs` 1 / 0 in libpd mode; 1 / 0 and 1 / 0 in hvcc mode). poly.pd's `Clear` loop is the same
  shape: a host-fed `poly` with a host-event `clear` stops at the depth cause inside `tabwrite`, its loop through `f`
  entered 48 times, the rollback blocked by the three voice tables (`mtabs` 3 / 0).
- **`ChiptuneGroovebox_v2`**: `[f]` -> `[select 0 25 ... 225]`; outlet 225 -> `[t b b]` -> `[random 199]` -> the
  number box -> `[f]` again. `random 199` never draws 225, so Pd runs the loop at most once; the simulator has no range
  for the draw, keeps both arms of the `select` and unrolls. The widening is refused by `random`'s seed cell
  (`rand_cells` 30 / 29).
- **`laserdave-karl`**, pd modes: `[f 0]` -> `[sel $arg]` -> `[0(` -> `[f 0]`, with `sel`'s right inlet set at run
  time by `[random 17]` -> `[+ 2]` (2..18): `0` never matches. Here the rollback succeeds, but the re-entry message is
  the constant `0`, not the widened header's run-time float, so the widened attempt forms no `Recur` and unrolls again.
  hvcc mode trips first on a longer loop through `metro`'s immediate output and `change` (`targets` 26 / 25, `todo`
  4 / 3, `rand_cells` 3 / 2 block the rollback).

The minimal form of the first shape, a metro- or host-driven `[3(` -> `[until]` -> `[print]`, builds in every mode.
hvcc mode expands `until` into hvcc's `until.pd`, whose counter re-enters `t f f` with a run-time float (measured by
printing both canonical bodies): pass 0 (no memo) unrolls to `MAX_DEPTH`, marks the header `widen` and retries with the
float bound to a fresh local (`+ -0.0`), while pass 1 meets its own busy memo key first and marks the header `flat`
only. Pass 1 binds the float for a `flat` header as pass 0 does for a `widen` one (`qsim.rs`, the widened retry), in
every mode, so the two passes' loops carry the same locals and the shared program equals the flat one; the pd modes,
whose `until` is not until.pd on the queue (section 87), took that binding already. The compliance suite's
`tests/cases/hvuntil.mk` rows build such loops from `[r go @hv_param 0 1 0]` and match hvcc's C exactly, trace
line-exact: `[4(` -> `until` -> `print` (hvuntil-plain), a `[f]` x `[+ 1]` counter body (hvuntil-fctr) and the counter
beside a `[delay 10]` the loop's bangs restart (hvuntil-delonly). A counter body that sends into a `[pipe 10]`
(hvuntil-pipe) is refused with the pd modes' loop text (its pending messages are not bounded in a loop). A host-driven
`[3(` -> `until` -> `[random 2]` -> `print` now builds in hvcc mode too (`queue: OK`; not rendered against hvcc); the
metro-driven one with a `[random 2]` stopped at the depth cause, entered 40 times, when measured before this fix.

**What a fix takes** (measured only where stated; none of it raises a limit):

1. A constant-count `until` (`PolySequer`, poly's `Clear`): fold `until.pd`'s counter so the loop unrolls exactly
   (8 rounds), which needs the simulator to read a cell no box ever writes as its creation value and a cell written with
   a constant earlier in the same dispatch as that constant (sound within one synchronous dispatch; an `If` arm that
   writes it makes it unknown after the `If`). Not measured. The alternative, keeping per-box allocations across the
   rollback, was measured: with `random` / table allocations kept, `PolySequer` fails the pass-0 / pass-1 self-check
   (the internal error above), so it first needs the `until` loop's flat and shared passes to agree.
2. A loop bounded by a value range (`ChiptuneGroovebox_v2`, `laserdave-karl` pd modes): a range per run-time float
   (`random N` gives 0..N-1, `+ k` shifts it) and per cell (the union of its writers' ranges), so that a `select` /
   `sel` / `moses` arm that cannot match is dropped. With the range the Chiptune loop has no re-entry; Karl needs the
   cell form. Not measured.
3. Any loop the simulator cannot bound (`laserdave-karl` hvcc mode, through `change` state): emit it as run-time
   recursion or a guarded loop, as hvcc's C does and as Pd does with its stack-overflow check, instead of unrolling it.
   This replaces the depth refusal for such loops, so it is the change that clears all three patches in every mode.
   A bounded tail `QStmt::Loop` cannot hold the Chiptune loop: with the allocations kept across the rollback (the
   experiment of point 1) its refusal becomes the loop cause, a recursion before the last step.

**Done for `until` in the pd modes (option 3, section 87):** the libpd / pdlang-mode queue builds Pd's `until` as one
run-time `QStmt::Loop` over its count cell, so neither the unrolling nor a value range (option 2) is needed for it; the
constant count, a run-time count (clickstrings1's `random 5` -> `+ 3`) and a bang stopped from the body all build. hvcc
mode and the other shapes above (Chiptune's `select` loop, Karl's `sel` loop) are unchanged. `PolySequer` and poly's
`Clear` were not re-measured.

## 87. A queue `snapshot~` beside an `env~`, and Pd's `until` on the run-time queue, libpd / pdlang mode

clickstrings1 (the FFT corpus, `metro`-driven, so only the run-time queue can take it) stopped at two queue refusals in
both pd modes: its two `snapshot~` (objects 6 and 13 of `pd clix`) with `QUEUE_SNAP_ENV_REFUSAL`, then the depth cause
through its root `until` (`[random 5]` -> `[+ 3]` -> `[until]` -> `pd seq16-d`). Both are lifted in libpd / pdlang mode;
hvcc mode keeps both refusals and their texts.

**`snapshot~` beside an `env~`.** In the pd modes a queue `snapshot~` has no armed store: a message loads its value
cell and outputs in the same body (Pd's `d_ctl.c:480-483`; section 32's Rule C is the hvcc-mode form), and `env~`'s
output is a zero-delay clock (`clock_delay(x->x_clock, 0)`, `d_ctl.c:687`) that the pd-mode queue already orders among
the clocks due by set time (`m_sched.c:88-110`). Nothing joint remains, so `bq_probe_cells` refuses only in hvcc mode.
The route: `c64_queue_entry`'s coupling check (`param_coupling_c64`) admits the edges into and out of a
`q_snap_node` `snapshot~` in a pd-mode patch that has an `env~`; a patch without an `env~` keeps its route (a
`snapshot~` beside a `threshold~` alone stays on the static schedule, `sigctl_tests`).

**`until`.** On the pd-mode queue `until` is Pd's object (`x_connective.c:1235-1251`), not hvcc's until.pd (section
12, which hvcc mode keeps; the pd-mode static schedule's `until` is below): `expand::pd_until_tmpl`, `[route bang]` -> a float through `[max 0]` ->
`[i]` (negative -> 0, truncated as the int `x_count`) or a bang as `[-1(` (run until stopped), stored in the count `[f]`;
then `x_run` = 1 (`[spigot]`'s right inlet) and the loop: `[spigot]` -> the count -> `[sel 0]` (zero: stop) ->
`[t b b f]` (count - 1, the outlet, the next round into the `spigot`). The right inlet's bang closes the `spigot`. Pd's
`until` posts no error for a count below 1 (until.pd prints `(heavy): input needs to be >= 1`). The loop re-enters the
`spigot`'s box with a bang, and the count and `x_run` are cells, so the simulator cannot unroll it: `QSim::send_loop`
makes every box of a pd-mode `until` expansion (`origin` = `until`) a widened header at once (`loop_attempt(.., true)`),
and only the box the loop re-enters recurs, so one `QStmt::Loop` with no carried locals holds it, its trip count the
run-time count. No exact attempt runs first, so a body that allocates queue state (clickstrings1's `random` seed cells
in `pd seq16-d`) cannot block a rollback. A re-entrant float into `until`'s left inlet from its own body is refused with
the loop cause (a recursion before the last step); a float into its right inlet stops it (Pd posts "no method").

**Measured** (release builds; rows p333a-j of `tests/cases/vanobj.mk`, on plibpd): every row inf dB
and line-exact vs libpd in both pd modes; the base refuses all ten. Unit tests: `control/snapenv_until_tests.rs`.
clickstrings1 now gets past both blockers in both pd modes (`dev queue-diag --all`: `queue: OK`); its first rows are
`tabwrite~` (node 112): "under -fcompat=libpd or pdlang, a patch with a delay line inside a signal sub-patch AND a signal
object that writes a table is not lowered", then `tabwrite~` (object 9 of `pd pvoclooprandom`) and two `tabsend~` of
`pd pddocpvoc`, after which it compiles (`blockers.py`). The other nine corpus patches' rows are unchanged.
Release irdiffs vs the base (default rows, `--base-tree`): libpd and pdlang (`--allow-lift`) `differing-outside-new=0`
(`lifted=0`; the 40 differing comparisons are the ten new rows); hvcc `differing-outside-new=2`, both the one row
`p332j_sel_right_before` (`mul`, `ctx`), whose `.ll` differ only in LLVM's run-to-run local value numbering (no diff
after renaming each function's `%name<N>` locals in order; the `.o` identical).

**`until` on the static loadbang schedule, libpd / pdlang mode.** A loadbang-only pd-mode patch (no timing class, no
host receive) folds `until` on the static schedule, where it is Pd's object too: `expand::expansion_mode` gives it
`pd_until_static_tmpl`, one `@hv __pd_until` primitive (`prims::PD_UNTIL`) between its two inlets and its outlet, and
`Sim::pd_until` runs `until_float` / `until_bang` / `until_bang2` as Pd does: a float sets `x_run` and `x_count`
(negative -> 0, truncated), a bang sets `x_count` to -1, then while `x_run` and `x_count` is nonzero `x_count` is
decremented and the outlet banged; a bang into the right inlet clears `x_run`. The loop is Pd's `while`, not a
recursion: every round is sent at the message's own depth, so a count is not bounded by the Sim's `MAX_DEPTH_SIM`
(4096) recursion, which `pd_until_tmpl`'s re-entering `[spigot]` would hit after about 1020 rounds (a counter of
1023 was refused as "control message recursion"). `x_run` / `x_count` are read again after each round, so a stop
from the round's own messages (`[sel]` or a `[spigot]` into the right inlet) and a count fed back into the left
inlet act as in Pd (the nested call leaves `x_count` 0, so the outer loop ends). Creation arguments are ignored
(`until_new` takes none). The scope rule of section 12 holds: an `until` whose output is not observed through
`print` keeps the "value computation is not modelled" text.

The static schedule refuses, by the user's `until` and never by running on: a count above `PD_UNTIL_MAX_ROUNDS`
(100 000, `MAX_SENDS`), naming Pd's count; a loop whose rounds need more than `MAX_SENDS` messages, naming Pd's count
for a float and, for a bang, that no bang into the right inlet stopped it (a bang never stopped hangs Pd: libpd's
driver did not return on rows `f84_un07` / `f84_un13`); and the messages Pd posts an error for, which a line-exact
trace cannot hold: a symbol (Pd: "no method"), a list of two or more atoms (`obj_list` sends the rest into the right
inlet, a `bang` inlet that posts an inlet error), and anything but a bang into the right inlet. A one-float list is
a count (`pd_defaultlist`). hvcc mode keeps libs/pd/until.pd on the static schedule (unit test
`until_counts_and_error_print`); the run-time queue keeps `pd_until_tmpl` above.

**Measured** (release builds; rows p336a-j of `tests/cases/vanobj.mk`, on plibpd): every row
inf dB and line-exact vs libpd in both pd modes. The base gives five rows hvcc's until.pd output (`a_counts`,
`d_bangsel`, `e_stopnew`, `h_spigot`: the `(heavy)` error print; `j_reenter`: until.pd's own count runs on after the
re-entry, 10 lines where Pd prints 7), refuses two (`c_k1000`, `i_k4096`: the recursion) and passes three
(`b_list`, `f_nested`, `g_arg`). Unit tests: `control/pduntil_static_tests.rs`. Release irdiffs vs the base
(`--sel until`, 312 rows, 34 with an `until`, `--base-tree`): hvcc `differing-outside-new=0`; libpd and pdlang
(`--allow-lift`) each `new-rows=10 differing-new=28 lifted=4 differing-outside-new=32`: the hvcc forms and ctllist
rows whose static schedule holds an `until` and whose output moves — `f84_un03` / `un04` / `un06` and
`l6_until_count_error_pack_symbols` (a count below 1: no error print), `f84_un07` / `un13` (a bang never stopped) and
`un08` (`3 9`) / `un09` (`symbol foo`), now refused, and `f84_un15` (a counter of 1000, lifted). By `tests/tools/plibpd.py` vs libpd, the four that compile on
both sides go from `differs` (hvcc's error print) to line-exact, `f84_un15` from refused to line-exact, and
`un08` / `un09` from `differs` (Pd posts an inlet error / "no method") to refused. The other 18 rows
with an `until` (three of them new) are identical (the same folded prints).

## 88. `list append` / `split` / `trim` / `length` on the run-time queue, and `list` creation atoms, libpd / pdlang mode

**Pd's rules** (pure-data f009fd8d, `src/x_list.c`). A message's atoms are a list's (`list` stripped; a bang the empty
list; `symbol s` and `float f` one atom) or, for any other selector, the selector then its arguments (the `_anything`
methods). `list append` sends message ++ stored (`list_append_list` / `_anything`, :210-255). `list split` takes
`n = (int) x_f`, at least 0: a list of at least `n` atoms leaves its tail by outlet 1 and then its head by outlet 0, a
shorter one leaves whole by outlet 2 (`list_split_list` / `_anything`, :637-659); its right inlet is a float inlet.
`list trim` makes a list whose first atom is a symbol a message of that selector and passes everything else unchanged
(:688-700). `list length` sends the atom count, a message's selector counted (:729-739). `list_new` (:825-856) gives
`list append` every creation atom (symbols too), `[list <float> ...]` is `list append` with all of them, `list split`
takes `atom_getfloatarg(1, ...)` (0 for a symbol, the rest ignored), and `list trim` / `list length` ignore theirs.

**What lowers.** `expansion_mode` (`expand.rs`, pd modes) puts the atoms of `list append <atoms>` and
`[list <float> <atoms>...]` after the type on the `@hv __list` node, gives `list split` its point as one float, and
drops `list trim` / `list length` atoms; hvcc mode keeps its creation-atom text. On the queue, `QSim::pd_list_q`
(`qsim.rs`) lowers the five types in the pd modes; `append` and `prepend` combine as section 85 says, and
`pd_list_shape_q` lowers `split`, `trim` and `length`. A queue message's shape is known at compile time (its float
atoms may be run-time locals), so every output's shape and outlet is decided at compile time: no new `QStmt` / `QE`.
`list split`'s point and `list append`'s stored list follow section 85's right-inlet rule (a constant at load, from a
message box only `loadbang`s feed, or any message of the creation atoms' shape, in cells: section 96); a split point
that is not one float, and a message of another shape, is refused by `` `list <type>`: a run-time right inlet is not
lowered by pdlang `` (`queue_list_right_refusal`, `queue_list_right_refusal_at`).
`list store` and every type in hvcc mode keep their refusals.

**Measured.** The p343 rows of `tests/cases/vanobj.mk` (on plibpd, 1128 of 1128 in both pd modes): 9 probes
(p343), each driven by a `metro` counter (so it builds only on the queue), audible through a value of the object's output
into a `sig~`, inf dB vs libpd and line-exact in its print trace in libpd and pdlang mode:

| Row | What | Lines |
|---|---|---|
| p343a_append | `list append 3` of a float, a list and a `foo $1` message | 33 of 33 |
| p343b_split_long | `list split 1` of a three-atom list | 22 of 22 |
| p343c_split_equal | `list split 2` of a two-atom list (an empty tail, then the whole list) | 22 of 22 |
| p343d_split_short | `list split 3` of a two-atom list (outlet 2) | 11 of 11 |
| p343e_trim | `list trim` of `list prepend foo`'s list (a `foo` message into `route foo`), a float, a list | 33 of 33 |
| p343f_length | `list length` of a float, a list, a `foo $1 2` message and a bang | 34 of 34 |
| p343g_symarg | `list append foo`, `list prepend a 1`, `[list 1 foo]` | 33 of 33 |
| p343h_right_load | `[5 6(` into `list append 1`'s right inlet and `[2(` into `list split 1`'s, at load | 33 of 33 |
| p343i_noargs | `[list]` and `[list split]` | 33 of 33 |

`listq_tests.rs` pins each type's queue lines for six message shapes (a list, a float, a bang, `symbol hi`, `foo 2`,
`list foo 2`) in both pd modes, split points past the message and negative, the right-inlet constants and refusals,
symbol creation atoms on both schedules, `list trim` / `list length` / `list split` with extra atoms, and hvcc mode's
texts.

## 89. Phase messages in the pd modes, and the time of a libpd-mode host send

1. **What Pd does.** `d_osc.c` (Pd 0.56-5): `phasor_ft1` stores any float, `x_phase = f`, and `osc_ft1` stores
   `x_phase = COSTABLESIZE * f`. The perform routines read the phase through `dphase = x_phase + UNITBIT32` (1.5 * 2^20,
   so bit 32 of the double's pattern has place value 1): `phasor~` outputs the low word times 2^-32, `osc~` takes its table
   index from bits 32..42 and its fraction from the low word, so its phase is the low 43 bits. Nothing is refused: a phase
   that hvcc's wrap leaves at exactly 1.0 is phase 0 (`phasor~` outputs 0, `osc~` cos(2 pi) = 1), a large or negative
   float wraps by the masking, an infinity or a NaN reads phase 0 (its low bits are 0).
2. **The queue.** In libpd and pdlang mode `qsim.rs` `phase_msg` stores the message's float, a constant or a run-time
   value, in the phase cell (`Store(c, v)`) and sets the pending flag (`Store(c + 1, 1)`); a bang or a symbol is ignored
   (`ft1` takes a float). hvcc mode keeps rule E (section 33) and its refusals.
3. **Where the phase applies.** `lower/abi.rs` `apply_queue_phase`, where a set flag lands (the pd block loop's delivery,
   or each sample's), converts the float as Pd does: `phasor~` takes the low 32 bits of `(double)f + UNITBIT32`; `osc~`
   takes the bits of `(double)(2048.f * f) + UNITBIT32` below 2^43 into the slot's two words (the bits above the low 11,
   then the low 11). A pdlang-mode 1-word `osc~` (`osc-1word`, docs/DESIGN-compat.md) has one 2^-32-cycle word and no
   block-end rounding: it takes the 43-bit phase rounded to 2^-32 cycles, ties to even, which is what Pd's block end does
   to it, so it differs from Pd only in the tick the message lands in and only for a phase whose low 11 bits are not 0
   (|f| below about 2^-9, or a negative one just below a whole cycle): `[1e-05( -> osc~ 300` 178.97 dB vs libpd.
4. **Not modelled.** For the rest of the tick the message lands in, Pd steps the double it formed, not yet normalised: after
   a non-finite float its phase does not move until the tick ends (it ends at phase 0), and from a float outside
   [-256, 256) (`osc~`) or [-2^19, 2^19) (`phasor~`) the double is past [2^20, 2^21) and steps on a coarser grid. pdlang
   steps the normal phase, so with a non-zero frequency the two end that tick at different phases.
5. **Entry.** A control route (a `metro`, a `del`, ...) into the phase of an `osc~` whose frequency is a signal
   (`q_osc_phase_target`) takes the queue in the pd modes (`c63_queue_entry`); hvcc mode keeps the static schedule's
   refusal. The same holds for a `phasor~` whose frequency is a signal (`q_phasor_phase_target`, the pd modes only):
   the queue gives it `osc~`'s phase cells and the plan keeps its signal-rate form (`queue_signal_phasors`,
   `PhasorMode::Signal`), whose phase word `apply_queue_phase` writes as `QPhase::PdPhasor`. A message box into its
   frequency inlet 0 is taken too: a float there is Pd's scalar, unused beside the signal, and `ft1 <f>` reaches the
   phase through the `[route ft1]` desugar.rs adds; any other message there is refused (`PD_PHASOR_INLET0_REFUSAL`).
   hvcc mode keeps the refusal. Rows: `tests/cases/phsph.mk`.
6. **Host sends.** Pd stamps a message with its logical time; libpd mode's `pdlang_host_send` (`queue_gen.rs`
   `QStmt::HostSend`) passes `print_ts()`, the time a `[print]` reports, as pdlang mode's does: a `metro 1` into an OWL
   output reports `@0.000, @1.000, @2.000, ...` as Pd does, not the tick starts. The reference machine (`queue.rs`)
   agrees.
7. **Tests and probes.** `lower/abi/queuephase_tests.rs` (the JIT vs a model of Pd's perform routines, bit for bit, both pd
   modes, at 0 and 440 Hz, constants and host floats incl. 1.0, 2.5, -1.7, 1e-05 and the non-finite ones at rest),
   `control/ctlsig_tests.rs` (`the_pd_modes_store_any_phase_float`,
   `a_metro_sets_a_signal_frequency_osc_phase_in_the_pd_modes`), `pdsample_tests.rs`
   `host_output_reports_its_own_time`; rows `tests/patches/vanobj/p350*` (`tests/cases/vanobj.mk`: exact and line-exact vs
   libpd in both pd modes).

## 90. A control `tabread` of a table one `tabsend~` writes, libpd / pdlang mode

Pd 0.56-5 (`src/d_array.c` at f009fd8d, `tabsend_perform`): at each run of its canvas a `tabsend~` stores `n = min(N,
points)` samples of its input into points 0 .. n - 1 (`N` the canvas's block length: 64 at the root, the `block~` length
in a reblocked canvas), a sample `PD_BIGORSMALL` flags as 0; the points from n on keep their values. A control `tabread`
runs at message time, between DSP ticks, so it reads the points the sender stored at the last run of its canvas, and
the table's load-time points before the first run (a `loadbang` reader). The signal side is
`docs/DESIGN-block-unit.md` BT5b19.

1. **The cells.** `prims.rs` `pd_sendtab_init` lists every table a control `tabread` names by its own argument and one
   `tabsend~` writes, with Pd's load-time contents (`pd_array_data` with the sender skipped); `build_queue.rs`
   `bq_tables` adds them to the run-time-written tables (`mtab_init`), so the queue's `tabread` reads the table's cells
   (`QE::CellAt`) exactly as over a table a control `tabwrite` writes (section 50). When `qsim.rs` `mtab_cells` makes
   the cells it also lists `(pd_mtab_send_key(sender), first cell, 0)` in `QueuePlan::mtabs`: the lowering finds the
   cells the sender stores into under that key (`pd_sendtab_sender` names the sender). No new `QE` / `QStmt`: the queue
   only reads the cells.
2. **The reference machine.** The cells hold the load-time points in `qsim.rs` / `queue.rs` (`QueuePlan::run_cell`): no
   signal object runs there, so a value a `tabsend~` stores is not modelled. The unit tests check the plan (the cells,
   their load-time points, the sender's entry) and the refusals (`control/tabsendread_tests.rs`); the JIT's values are
   checked against a model of Pd's rule in `lower/eval/tabsendread_tests.rs` and against libpd by the suite's
   `tests/cases/tabsendread.mk` rows.
3. **What stays refused**, each naming the shape (`pd_sendtab_init`, before the queue is built): two `tabsend~` boxes of
   the table ("both write ... a table two `tabsend~` objects write is not built"); a `tabsend~` beside another writer or
   addresser ("... and `X` (node M) may write too (a table a `tabsend~` writes beside another writer is not built)": a
   `tabwrite~`, a `soundfiler`, a `send` to the table, a message box naming it, a `;` message, which the queue sees as
   a message box into an `s NAME`); a control `tabread4` ("over such a table only a control `tabread` is built"); a
   table of more than `PD_MTAB_MAX_LEN` points. A control `tabwrite` / `array set` beside the sender keeps section 50's
   refusal of the second writer, the `array` readers `pd_array_spec`'s ("`tabsend~` (node N) may write it"), a message
   whose receiver is named at run time (`[; $1-spect const 0(`) the lowering's `pd_tabsend` text, and the signal readers
   other than `tabreceive~` (`tabread~`, `tabread4~`, `tabosc4~`, `tabplay~`) theirs. The static schedule keeps its
   refusal of the reader (`pd_table_contents`); a `loadbang` reader is built on the run-time queue instead, its message
   reading the cells before the first tick. hvcc mode is unchanged. A `const` sent to such a table is one more writer of
   its cells (section 91).

## 91. Pd's array methods sent to a table's name, libpd / pdlang mode

Pd 0.56-5 binds every `table` / `#X array` to its name, so a message sent there (a `;` part of a message box, `[s
NAME]`, `[send NAME]`) runs the `garray` method of its selector at message time (`src/g_array.c` at f009fd8d
~1382-1426). A list is `garray_list` (`prims.rs` `pd_garray_list`: a loadbang list of constants folds into the table,
the other forms are refused, `PD_TABLIST_*`); `const [g]` (`garray_const` ~942) sets every
point to `g`, 0 with no argument. The signal side is `docs/DESIGN-block-unit.md` BT5b20.

1. **Which tables are cells.** `prims.rs` `pd_const_tables`: a declared table something reads (`pd_table_read`: a
   control or signal reader, an `array` box) that a `[s NAME]` / `[send NAME]` fed by a message box starting with `const`
   sends to (`pd_const_sender`), unless every message sent to it is the same `const` from `[loadbang]` alone
   (`pd_loadfill_of`: that table keeps its constant points, the lowering's load-time fill). `pd_mtab_init` lists each one
   with its load-time points (a table one `tabsend~` writes is `pd_sendtab_init`'s); every send of the table is then a
   writer of those cells (`pd_table_send_writes_cells`), not a second writer, beside a control `tabwrite` / `array set`
   or the one `tabsend~`. A patch with such a table builds on the run-time queue (`plan.rs`, beside the `tabwrite` rule).
2. **The statement.** `qsim.rs` `pd_garray_method_q`, from `send_to_name`: a `const` with no argument or one constant
   float into cells is `QStmt::Fill { base, len, v }` (`queue.rs`: every cell of the run set to `v`; `queue_gen.rs`
   `mtab_fill`: a loop of stores from point 0); a list into cells is `garray_list` on them, one `QStmt::StoreAt` per
   point it reaches from a constant start index. Every walker that reads a `StoreAt` as a write of its whole span
   (`range.rs`, `bounds.rs`, `build_queue.rs`'s renaming) reads a `Fill` so. A `const` into a load-time table that is
   not cells, on the loadbang chain before any read of it, folds into the table's contents as a list does. On the static
   loadbang schedule (`sim.rs`) a `const` sets the simulation's copy.
3. **The reference machine** runs `Fill` on its cells, so a control `tabread` after the message reads the constant
   (`control/constmsg_tests.rs`, on `QueuePlan::run`).
4. **`[$0] -> [; $1-NAME ...(`.** `desugar.rs` `lower_pd_dollar0_msgs` (libpd / pdlang mode, before `lower_pd_sends`): a
   message box whose every source is one `[$0]` box (an object box whose text the loader resolved to its canvas's `$0`,
   Pd's `[float]` of it) that only bangs reach, or nothing, gets that number as its `$1`, so each token holding `$1`
   inside a longer symbol is rewritten with it (`binbuf_realizedollsym`, `src/m_binbuf.c` ~530); a `;` part to
   `$1-NAME` becomes a constant send. A box with any other dollar symbol is left as it is: the static schedule realises
   it at message time (section 94).
5. **What is refused**, by name, in both pd modes (`pd_garray_method_err` makes it the patch's diagnostic whatever route
   the patch took): any other selector than `normalize` (section 102) into a table something reads
   (`pd_garray_method_refusal`: "a `sinesum` message sent to table `tl` (Pd's garray method changes the table's points
   at message time) ..."; before, a `const` or another method into a load-time table a control `tabread` reads was
   dropped silently); a `const` whose argument is not one
   constant float (`PD_TABCONST_ARG_REFUSAL`); a `const` at run time into a table that is not cells, or into one `array
   size` resizes (`pd_tabconst_runtime_refusal`). The second writers sections 50 and 90 refuse keep their texts (two
   `tabsend~`, a `tabwrite~`, a `soundfiler`). hvcc mode is unchanged.

## 92. Run-time seed: a `seed` whose value is known only at run time, libpd / pdlang mode

Pd's `random_seed` (`src/x_misc.c:86-89`) and `array_random_seed` (`src/x_array.c`) set `x_state = f`, a `t_float`
into an `unsigned int`. gcc x86-64 converts it through a 64-bit `cvttss2si` and keeps the low 32 bits: `-1` gives
4294967295, `0.5` gives 0, `2^32` gives 0, and NaN or `|f| >= 2^63` (the infinities included) gives
0x8000000000000000, low half 0. `pdrandom.rs` `pd_random_seed_of` is that conversion.

1. **The statement.** A constant `seed f` into a queue-lowered Pd `random` or `array random` stays a
   `QStmt::SetBits` of `pd_random_seed_of(f)`. A run-time `f` (`[f] -> [seed $1(`, a counter, a float atom, an nbx)
   is `QStmt::PdSeed { cell, f }` on the box's state cell (`qsim.rs` `send_pd_prim`, the `PD_RANDOM` arm, and
   `pd_array_walk_q`'s `seed`): the state cell holds the u32 as bits, as for `SetBits`, and every walker that reads a
   `SetBits` as a non-`Store` write of its cell (`bounds.rs`, `t4.rs`, `range.rs` through `non_store_cells`) reads a
   `PdSeed` so; `build_queue.rs` renames its value.
2. **The conversion at run time.** `queue.rs` (the reference machine) applies `pd_random_seed_of` to the value.
   `queue_gen.rs` emits `fabs(f) < 2^63` (ordered, so false for NaN), a `select` of `f` or 0.0, `fptosi` to i64 and a
   truncation to i32, stored into the cell's word. The guard is needed: LLVM's `fptosi` is poison outside i64's range,
   and `llvm.fptosi.sat.i64` gives `i64::MAX` (low half 0xFFFFFFFF, not 0) for a large positive value.
3. **Tests.** `pdrandom_tests.rs` `queue_seed_values` (the run-time form is a `PdSeed` on the random's cell,
   both pd modes) and `queue_seed_conversion` (the interpreter's draws after a seed of NaN, +-0, -1, 0.5, 2^32, 2^63,
   -2^63, +-inf equal the model's); the rows `tests/cases/randseed.mk` (`tests/patches/randseed/prs_*`: a counter, the conversion's cases on
   run-time values, two `random`s seeded from one value, a float atom, an nbx, `array random`, a load-time computed
   seed), `exact` + `trace` vs libpd in both pd modes. A loadbang-only `[f 13] -> [* -2.5] -> [seed $1(` is not on the
   static loadbang schedule (it refuses the value computation, "value computation is not modelled by the static
   loadbang schedule"), so it builds on the queue too.
4. **What is left.** A symbol into a value object keeps `QUEUE_VALUE_REFUSAL`. hvcc mode is unchanged: its `random`
   is hvcc's `__random`, whose run-time seed is still refused. The corpus patch qtfm1 (13 `[seed $1(` boxes fed by an
   nbx-loaded `[f]`, into `random 128` sequencers) stopped at this refusal only; with it lifted, `blockers.py
   --queue` finds no refusal in either pd mode (`queue: OK`; the one `bang~ -> t` coupling stays), and the compile of
   the unedited patch grows in the codegen's signal lowering until an 8 GB address-space cap aborts it (exit -6 with no
   error line, 40-50 s): that growth is the lowering's, not the queue's.

## 93. What one compile spends on the run-time queue plan

A compile builds the queue plan (`build_queue`) more than once: in the pd modes a patch that sends to a table's
name builds it on its route (`plan::tabw_queue_plan`) and again in `ControlPlan::check_pd_table_lists`, and the codegen
and `params.rs`'s coupling check call it again. Each build is not memoised; it is kept cheap instead.

1. **Where the time went.** Each build's cost was the expansion (`queue_libs::expand_queue`), which replaces one value
   or library box per round, picking the first such box in node order. Every round asked every object it passed over
   whether it had an incoming edge, a scan of the whole edge list, before it looked at the box's class: O(rounds x
   nodes x edges). The corpus patch qtfm1 (4137 nodes after the front end) spent 3.6 s of its 3.9 s build there, and its
   libpd-mode compile built the plan twice (8.5 s in all).
2. **Now.** The input scan is asked only of a box the round picks (and of an unnamed `bng`, whose pick depends on it),
   so a round costs one pass over the nodes and one over the edges. Every pick, and so every expanded patch, is the
   same. qtfm1's build takes 0.43 s (0.16 s of it the expansion); its `-c` compile 1.9 s in both pd modes, `dev
   queue-diag --all` 0.76 s.
3. **Test.** `qexpand_scan_tests.rs`: an expansion of a patch with 2000 plain boxes asks for an input fewer than 100
   times (the old loop asked 10015 times) and expands the same boxes.
4. **What is left.** The second build of the same plan (about 0.4 s for qtfm1) stays: memoising it needs a key over
   the patch and every per-thread setting the build reads (`text_line_cap`, `--max-pending-messages`,
   `--host-receive`, the test switches), for a saving smaller than the remaining rest of the compile.

## 94. Message-box atoms: dollar symbols on the static schedule, libpd / pdlang mode

A message-box atom is a number, a symbol, `$N` (N >= 1: element N-1 of the incoming message) or, in Pd, a dollar
symbol (`A_DOLLSYM`: a symbol holding `$N` among other text, `$1-tbl`, `pre$2`, `$1-$2`; Pd's `binbuf_text`,
`src/m_binbuf.c` at f009fd8d ~150-195, read here by `pdlex::restore_raw`). hvcc mode refuses a dollar symbol and every
`$0` ("message atom `...` ($0 / non-numeric $) is not supported"), as before (C3). In libpd and pdlang mode the static
loadbang schedule, at the loadbang instant and at the dispatches of the build that models the lifted classes
(`Sim::folds_at`), realises one as Pd does (`dollsym.rs`):

1. **The rule.** `binbuf_realizedollsym(s, ac, av, 0)` (~530-583, with `binbuf_expanddollsym` ~493-522): each `$`
   followed by what `strtol` reads as a number is replaced by that argument's text, a symbol by its name, a float by
   `atom_string`'s `%g` (`src/m_atom.c`: 0.5, 1e+06, 1.67772e+07; `makefilename.rs` `g_text`); a `$` no digit follows
   stays. The result is a symbol whatever it spells (`12` stays a symbol; `bang` / `stop` read as the box's own
   `bang` / `stop` atoms do). `dollsym.rs` `pd_realize_dollsym`.
2. **As an argument** (`msg.rs` `parse_msg_tokens_pd` gives `BoxAtom::DollSym`; `substitute` realises it from the same
   message as the box's `$N`). Out of range (`$2` of a one-atom message, a bang into the box: Pd's box gets no argument
   then) Pd posts "argument number out of range" and sends the symbol unrealised (~738-747): refused by name
   (`dollsym_range_refusal`, "message atom `$2-x`: `$2` beyond the incoming 1-atom message ...").
3. **As a `;` destination** (~663-672). `desugar.rs` `lower_pd_sends` wires the part's box (marked with the symbol,
   `pd_dollsym_dest`) to one `[s NAME]` per receive or table name of the patch the symbol can realise to
   (`pd_dollsym_candidates`: each `$N` matches any text), so every analysis that follows sends by name sees a superset
   of where the message goes; the simulation (`Sim::pd_dollsym_send`) realises the name and sends to that `[s NAME]`
   alone. A table there takes Pd's `garray` method as a constant send does (section 91: a list, `const`; any other
   method into a table something reads is refused); a value object whose output reaches a send to a declared table is
   observed through it (`observable_values`), so `[$0] -> [pack f f] -> [; $1-tbl resize $2(` (an abstraction's
   load-time resize of its own table, the FFT corpus's timbrestamp1) builds. Refused by name: a reference out of
   range (Pd posts "not enough arguments supplied" and skips the message, `dollsym_dest_range_refusal`) and a name no
   receive or table has (Pd posts "no such object", or reaches an object pdlang does not model there,
   `dollsym_dest_none_refusal`). A `set` into such a box is refused (`Sim::pd_msg_method`).
4. **A message box's `$0` is 0**, as in Pd: `binbuf_eval` sets a whole `$0` to `canvas_getdollarzero()` (~724-726)
   and `binbuf_realizedollsym` realises a symbol's `$0` from the same value (`dollarnull`, ~539), and no canvas is
   current when a message box fires, so that is 0 (`src/g_canvas.c` ~273-280; libpd at loadbang: `[$0 7(` prints
   `b: 0 7`, `[symbol $0-x(` `c: symbol 0-x`). After section 91 item 4's rewrite of a box a `[$0]` feeds,
   `desugar.rs` `lower_pd_msg_dollar0` rewrites each token that is then a constant (`dollsym.rs` `pd_msg_dollar0`: a
   whole `$0` is `0`, a symbol whose only references are `$0` the plain symbol, `$0-x` is `0-x`, `pre$0` is `pre0`),
   so the static schedule and the run-time queue read it as any constant, a `;` part's receiver `$0-r` included (a
   constant send to `0-r`; libpd delivers it to `[r 0-r]`). A symbol that also holds a `$N`, N >= 1 (`$0-$1`), stays
   a dollar symbol: `pd_dollsym` puts 0 in place of its `$0` (`zero_dollar0`), and the rules above realise the rest.
   A symbol whose constant text would read as a number (`$0.5`) is left to that path too. No warning: this is Pd's
   value. hvcc mode keeps the refusal (`h13_dollar0-hvcc`).
5. **The run-time queue** realises a dollar-symbol argument (`qsim.rs` `QSim::box_atoms`, `dollsym.rs`
   `QSim::pd_dollsym_q`; libpd: `[f 5] -> [$0-$1(` prints `d: 0-5` each `metro` tick, `[$1-x(` `d: 5-x`). Constant
   arguments (a box's constant atoms, a constant symbol) make a constant symbol by item 1's rule. One run-time
   argument `$k` (referenced any number of times in the symbol) is bounded by the queue's domain analysis
   (`makefilename.rs`'s probe generations, `MkKind::DollSym` per message and atom; `symvals.rs` `pd_name_ids` runs
   it for a patch with a fed box holding such a symbol, `dollsym.rs` `pd_dollsym_arg_box`): a float the analysis
   bounds to one value is that value's `%g` text, a constant; a run-time symbol (an id) is a lookup on the id over
   the ids it is bounded to (at most 4096), each id's realised string interned at compile time, so the output is an
   id of the queue's symbol table (docs/DESIGN-symbols.md section 1) that `print`, `sel`, `route`, `symbol` ... take
   as any run-time symbol. Refused by name: a float that may take more than one value ("message atom `$1-x`
   realised from `$1`, a run-time float the queue's interval analysis does not bound to one value (its `%g` text over
   a range of floats), is not supported on the run-time queue": the `%g` text of an open set of floats is
   docs/DESIGN-symbols.md Q6, which keeps run-time float formats refused; a counter's float is one), an id from an
   open set or whose realised string `print` would escape, two different run-time arguments in one symbol, and a
   reference past the incoming message (item 2's `dollsym_range_refusal`, checked before `pd_dollar_posts` pads the
   arguments; a bang into the box names no argument). A dollar-symbol destination keeps
   `DOLLSYM_DEST_QUEUE_REFUSAL` ("a `;` message whose destination is a dollar symbol (`$1-NAME`) is not supported on
   the run-time queue ..."). Item 4's constants are not dollar symbols there. hvcc mode keeps the message-atom
   refusal.
6. **Not lowered.** A load-time `resize` of a table something reads stays refused as before (a constant `;` part's too:
   `prims.rs`'s second-writer refusal of `array size` / `tabread` over it), so a row cannot print the new size.
7. **Tests.** `control/dollsym_tests.rs` (the rule, an argument, two dollars in one symbol, the float text, a
   destination, each refusal, hvcc mode); the compliance suite's `tests/cases/dollsym.mk` (`pdollsym_*`: the resize,
   arguments into `print`, a destination into `[r 7-x]`, two abstraction instances each resizing its `$0` table, one
   from a `del` bang), `exact` + `trace` vs libpd in both pd modes. A message box's `$0`: the `dollar_zero_*` tests
   (the constants, a whole `$0`, `$0-x`, `pre$0`, `$0-$1` on the static route, the queue's values and its refusal of
   `$0-$1` fed a bang, the `;` receiver, hvcc mode) and `tests/cases/msgdollar0.mk` (`pmd0_*`: at load, mixed with
   `$1`, from a `metro` on the queue, a `;` receiver). The queue's dollar symbols (item 5): the `*_on_the_queue` and
   `*_are_refused` tests of `dollsym_tests.rs` (a one-valued float, a run-time symbol, an open float, two run-time
   arguments) and `tests/cases/emsg.mk` (`emsg_e_*`, `emsg_f_*`, `emsg_g_*`: `[f 5]` into `[$0-$1(` and `[$1-x(`,
   a run-time symbol into `[$1-x $0-$1(`, each from a `metro`).
8. **A `$N` past the incoming message** (`$2` of a one-atom message). Pd's `binbuf_eval` (case `A_DOLLAR`, ~722-737) posts
   `error: $N: argument number out of range` for a message box and uses the float 0, one post per such atom in the
   message's order, then sends the message. In libpd and pdlang mode both routes do the same: on the static
   schedule `msg.rs` `substitute` puts 0 there and returns each such N, and `Sim::pd_range_posts` posts them before
   the box sends (per part of a `,` box, before that part), as `Sim::pd_badarg_post` posts (`Sim::pd_error_post`: a
   print op at the loadbang instant and at a dispatch of the lifted build, an event on the timed path; any other
   build refuses it at a dispatch: "`$N` beyond the incoming K-atom message, from a scheduled del bang, which
   vanilla Pd answers with ... is not modelled by the static schedule"); on the run-time queue `QSim::pd_dollar_posts`
   pushes the posts and pads the arguments with 0 (a `-fhost-gui` click into a box with a `$2` is one such message).
   hvcc mode keeps the refusal "`$N` beyond the incoming K-atom message (hvcc stops its run there)" (C3). A dollar
   symbol out of range keeps its own refusal (item 2). A bang into the box is a message of no atoms, as Pd's
   `message_bang` (`src/g_text.c` ~407-410) evaluates it, so each of its `$k` posts and is 0: `pd_dollar_args`
   (sim.rs, symvals.rs) maps a bang to no atoms on the static schedule and on the queue (a plain box and a box with
   a `;` target `$k`), and the timed path does the same for a bang. A constant `;` target (`[; x $1 7(`, desugar.rs
   `lower_pd_sends`) is a plain box into an `[s x]`, so it posts and sends `0 7`. A `;` target `$k` past the
   message's atoms (every `$k` target, for a bang) keeps the refusal "a message box `;` target `$k` whose argument
   is not a symbol, or past the incoming message's atoms ... is not lowered" (Pd posts `$k: not enough arguments
   supplied` and skips that part), before any part is built. hvcc mode reads the bang as its message's one atom
   (its `$1` is the bang, a `$2` keeps the refusal above). Tests: `control/msgrange_tests.rs` (at load, two atoms,
   a `,` box, a `del` dispatch on each static build and the timed path, a `metro` on the queue, hvcc mode; a bang at
   load, from a `del`, from a `metro`, into a `;` box at load and on the queue, into a `;` target `$k`) and
   `tests/cases/msgrange.mk` (`pmr_*`), `tests/cases/bangmsg.mk` (`pbm_*`) (the same shapes, `exact` + `trace` vs
   libpd in both pd modes; hvcc mode's refusal, the `;` target `$1`'s refusal).

## 95. A control send at a scheduled dispatch, libpd / pdlang mode

In libpd and pdlang mode the build that models the lifted classes (`Sim::line_static`, section 2's dispatch rule) routes
a control send that a scheduled dispatch reaches (a `del` bang, a modelled control `line`'s grain tick) as the loadbang
instant routes it. hvcc mode keeps the refusal "a control send reached from a scheduled del bang is not supported (only
the loadbang instant routes control buses)" (C3), and a patch an earlier route builds keeps it.

1. **The rule.** Pd's `[s NAME]` calls what the name is bound to at once (`send_float` / `send_bang`,
   `src/x_connective.c` at f009fd8d ~256-264); a message box's `;` part does the same from `binbuf_eval` (`target =
   s->s_thing`, `src/m_binbuf.c` ~674). Several receives of one name are a bindlist, which calls them in list order
   (`bindlist_float` and the other methods, `src/m_pd.c` ~80-110), and `pd_bind` puts each new receive first (~129-154):
   the receive created last is called first. So the receives take the message at the dispatch's instant, in that order,
   and what they reach is folded there (`Sim::folds_at`: a binop, a lifted value object, a `print`, a `sig~` value) with
   the state each object carries from the loadbang instant and the earlier dispatches. `Sim::send`'s `s` / `send` arm
   walks the same receive list (`Sim::bus`) at a dispatch as at the loadbang instant; the `;` parts are the sends
   `lower_pd_sends` makes of them, so both forms take that arm. The dispatch's ops stay constants: no codegen changes.
2. **Kept refusals.** A send to a table's name at a dispatch: `PD_TABLIST_RUNTIME_REFUSAL` (the static schedule writes a
   table's contents at load only; Pd's `garray` methods at load: section 91). A message into a `block~` through a
   receive keeps the edge refusal ("message edge from `r` ... into the signal-only object `block~`"). A receive the build
   exposes to the host (`--host-receive-all`, or `--host-receive NAME`) is not modelled on the static schedule: the host
   may send between two dispatches, so the patch takes the run-time queue first, as one with only a load-time sender
   does (`ControlPlan::build_on_stack_lift`'s host-receiver entry, `host.rs` `plain_host_recvs_all`). A `,` message box into a control `line` keeps its refusal
   at the loadbang instant, with or without a send after the line.
3. **Tests.** `control/simdelsend_tests.rs` (a send and a `;` part from a `del` bang, a counter two dels send, three
   receives in Pd's order, a `line`'s ticks into a send, a receive sent at load and at a dispatch, and the kept
   refusals); the compliance suite's `tests/cases/delsend.mk` (`pdelsend_*`: the same shapes), `exact` + `trace` vs libpd
   in both pd modes.

## 96. Lists' stored lists set at run time: `list append` / `prepend` / `split`'s right inlet, libpd / pdlang mode

**Pd's rule** (`src/x_list.c` at f009fd8d). `list append` / `prepend` keep a copy of the last message into the right
inlet (`x_alist`: `alist_list` stores a list's atoms, a bang the empty list; `alist_anything` the selector and its
arguments, :99-137), initially the creation atoms; a message into the left inlet sends message ++ stored (`append`) or
stored ++ message (`prepend`), the stored atoms copied before anything is sent (:210-309). `list split`'s right inlet is
a float inlet onto `x_f` (`floatinlet_new`, :632); the left inlet reads `int n = x_f`, at least 0 (:637-659).

**What lowers** (`qsim.rs` `pd_list_q`, `pd_list_entry`, `pd_list_set_q`; the queue's pd modes; hvcc mode unchanged).
At an object's first message the queue fixes how it keeps its stored list (`LStore`): a compile-time value when the
right inlet has no sender or only constants the init target sends (section 85), otherwise **queue cells** in the
creation atoms' shape (`LStore::Cells`): one state cell per float creation atom (its initial value that atom; for
`split`, one cell for the point, the first creation atom or 0), each symbol kept as it is (`LSlot::K`). The cells are
allocated where the object is first reached, like a pd binop's `x_f1` cell, so both passes allocate them in one order.

- A right-inlet message of that shape (as many atoms; a float, constant or run-time, where the creation atom is a float;
  the same symbol where it is a symbol) is a `QStmt::Store` of each float into its cell; `split` takes one float.
- A left-inlet message loads each cell (`QE::Load`) when it arrives, then combines as section 85 says: every output's
  shape is still known at compile time, only its float values are run-time. `split` loads its point and truncates it as
  Pd does (`QE::PdIdx` over `len + 2` cases, `cvttss2si`, clamped at 0): one `QStmt::If` on `QCond::BitsEq` per split
  position `0 ..= len` (outlet 1 the tail, then outlet 0 the head), and one for any point past the end (outlet 2).
- A message of another shape (another atom count, as `list append` with no creation atom set to two floats; another
  symbol, a float where the creation atom is a symbol or the reverse, a run-time symbol; a split point that is not one
  float) keeps the refusal, its text followed by what differs (`queue_list_right_refusal_at`, `host.rs`), e.g.
  `` `list append`: a run-time right inlet is not lowered by pdlang (a message of 2 atoms into a stored list of 1: its
  length would be known only at run time) ``. A list whose length is known only at run time stays out of scope.

**A constant set at load after the list was read.** With a compile-time stored list, the init target may send the left
inlet before a later `loadbang`'s constant replaces the list (a metro the first-created `loadbang` starts, `plr_a_load`):
the init target is straight-line code generated in execution order, so each dispatch sees the list as generated so far.
Each such replacement moves `QSim::lprep_epoch`, which is part of pass 1's memo key (a body generated with the old list
is not reused after it) and which a loop attempt cannot roll back (`QSim::loop_rollback` refuses to widen).

**Tests.** `control/listright_tests.rs` (the cells and statements of `append`, `prepend` and `split`, a symbol and a
float, both orders of a set and a use in one dispatch, the load-time replacement, the refusals with their details, hvcc
mode); `control/listq_tests.rs` and `control/listprep_cl0_tests.rs` keep the refusal of the shapes still refused. The
compliance suite's `tests/cases/listright.mk` (`plr_*`, 6 patches, metro-driven, audible): `exact` + `trace` vs libpd in
both pd modes, 24 of 24 (each refused on the base).

## 97. A bang into a class with no bang method, libpd / pdlang mode

A Pd class with neither a bang, a list nor an anything method answers a bang with `pd_defaultanything`'s post
(src/m_class.c at f009fd8d), `<class>: no method for 'bang'`, and sends nothing; the libpd trace holds the post as an
`error:` line (AGENTS.md section 6). The pd modes model it where the patch builds:

- **The static loadbang schedule and the timed path** (`control/sim.rs`). `sel` / `select` are answered at their
  `__switchcase`, `moses` at its `t a a` (`symvals::pd_no_bang_entry`); every other class is one table,
  `PD_NO_BANG_CLASSES`: `mtof` `ftom` `powtodb` `rmstodb` `dbtopow` `dbtorms` (x_acoustics.c), `sin` `cos` `tan` `atan`
  `sqrt` `exp` `abs` `wrap` (x_arithmetic.c), `stripnote` `makenote` (x_midi.c), `line~` (d_ctl.c). Not `sig~`: the pd
  modes put a `sig~` of their own in front of a message-fed signal inlet (`+~`'s right inlet), which stands for that
  object's inlet and which the schedule does not tell from a user's, so a bang into a user `sig~` still lacks the post
  (a marker on the inserted `sig~` would let it). Keyed on the
  user's box (`syn_origin`, or the node itself for a class that is one node) and the node of its expansion the left
  inlet feeds, the check is made in `Sim::emit` on each connection that enters the box from outside it: a bang there is
  the post, once per box however many of its nodes the connection feeds (`makenote`'s `unpack f f f` is three
  `__slice` nodes), and the connection is not followed. On the timed path (a patch with `pipe`, `makenote`'s own) the
  post is an event at the current time, as a `print`'s; on the static schedule a post at a scheduled `del` dispatch is
  refused (`a bang into `<class>` from a scheduled del bang ...`) where the schedule does not print at a dispatch's
  time, so such a patch takes the timed path (`sel` / `select`'s too, `selbang_tests.rs`).
- **The run-time queue** (`control/qsim.rs`) posts too, by the same rule: `QSim::emit` checks each connection a bang
  takes (`symvals::pd_no_bang_box_q`, keyed on `QSim::origin` as the static check is on `syn_origin`), pushes the
  post (`symvals::pd_bang_qpost`, an `error` print) once per box and does not follow the connection. Its classes are
  `PD_NO_BANG_CLASSES` and `symvals::PD_NO_BANG_QUEUE_CLASSES`, the classes the pd modes build on the queue whatever
  feeds them, one node each: a control `line` (x_time.c; the node `prims::PD_LINE`), `tabread` `tabread4`
  `tabwrite` (d_array.c) and `delread~` (d_delay.c), each with a float method and selectors only. The check is on
  the connection, so a metro bang, a `del` dispatch, a loadbang the queue takes and a host bang into a receive
  (`--host-receive-all`, an `@hv_param` receive) all post; a float keeps its path. `sig~` is left out on the queue
  for the static schedule's reason. `moses` is answered in `QSim::send_inner` at its `t a a`, `sel` / `select` at
  their `__switchcase`, `poly` (poly.rs) and `text get` / `text delete` (text.rs) in their own lowerings; `vline~`
  posts there already (`vline~: no method for '<sel>'`).
- A bang into `list fromsymbol` is refused by name at compile (section 12; Pd only posts: a candidate for a tolerant
  accept). A bang into a right
  (float) inlet is Pd's other post, `inlet: expected 'float' but got 'bang'`, not modelled here.

hvcc mode is unchanged (hvcc's `makenote.pd` sends the bang on as a note; no class posts). **Tests.**
`control/nomethod_tests.rs` (control classes, `line~`, `sig~`'s missing post, a float then a bang through one box,
a `del` dispatch on the timed path and its static refusal, `makenote` on the timed path, hvcc mode; on the queue: a
metro bang into each class, a float then a bang, `makenote` with floats between bangs, a host bang into `mtof`, hvcc
mode's queue); `control/delreadtime_tests.rs` (a host bang into `delread~`'s receive: the post only);
`control/selbang_tests.rs` (`sel` at a `del` dispatch, on the timed path). The compliance suite's
`tests/cases/nomethod.mk`: `pnm_*` (the static schedule and the timed path: the 17 classes, a `del` dispatch, a
sub-patch, one trigger into `wrap`, `makenote` and a note; `text get`, `text delete` and `poly` on the queue) and
`pnmq_*` (the queue: `loadbang -> metro 300 -> [CLASS]` for the 22 classes, a host bang into `mtof`, `makenote`
with a float between bangs), each `exact` + `trace` vs libpd in both pd modes (each trace fails on the base).

## 98. `trace`, libpd / pdlang mode

Pd's `trace` (src/x_interface.c at f009fd8d, `trace_new` / `trace_anything`) passes every message of its left inlet
unchanged while its count (`x_f`, the right inlet's float, 0 at creation) converted to `int` is <= 0. A positive count
with Pd's tracing off (`backtracer_cantrace`, src/m_obj.c: set only by a `pd set-tracing 1` message) posts `trace
requested but tracing is not enabled` (an `error:` line of the libpd trace), sets the count to 0 and sends nothing.
The optional name only labels the backtrace. `desugar::trace::lower_pd_traces`, one of `desugar_gui`'s pd-mode
rewrites, turns the box into vanilla boxes the static schedule and the queue already lower:

- the right inlet unconnected: a `[t a]` (the count stays 0);
- connected: `[t a b]`; its `b` bangs a `[f]` holding the count (the right inlet's connections go to `f`'s right
  inlet), `[>= 1]` (`(int)x_f > 0`) -> `[t f f]`: first `[== 0]` opens or closes a `[spigot]`, then `[sel 1]` ->
  `[t b b]`: the post (`[trace requested but tracing is not enabled(` -> `[print error]`) and `[0(` into the count;
  the `a` goes through the `spigot` to a `[t a]` holding the box's outgoing connections. The count is read before the
  message is sent, as Pd reads it.

The libpd library honours `pd set-tracing 1` (a probe on the suite's oracle prints `trace: ...` and a `backtrace:`
block): in a patch holding a `set-tracing` atom, a `trace` with its count inlet connected is left and refused
(`TRACE_TRACING_REFUSAL`); one with it unconnected still lowers. A name argument that is a float other than 0 fails
Pd's creation (`A_DEFSYM`): that box keeps the unknown-class refusal. hvcc has no `trace`: hvcc mode is unchanged.
A symbol or selector message through the counting graph on the static schedule needs `spigot`'s `__if` among the
symbol-ready primitives (`sim::pd_sym_ready`: Pd's `spigot_anything` passes any message). **Tests.**
`control/desugar/trace_tests.rs`; the compliance suite's `tests/cases/trace.mk` (`ptrc_*`, 5 patches: the five kinds
of message through an unconnected and a connected count, a count of 2, negative and fractional counts, a metro on
the queue): `exact` + `trace` vs libpd in both pd modes, 20 of 20 (each row fails on the base).

## 99. Load-time loadbang order, libpd / pdlang mode

Pd fires the loadbangs of a patch it opens by one walk of the canvas tree, `canvas_loadbang` (src/g_canvas.c
1137-1180 at f009fd8d): `canvas_loadbangabstractions` walks a canvas's boxes in list (file) order, gives an
abstraction instance the whole walk (`canvas_loadbang`, so its own nested instances first) and searches a `[pd]`
sub-patch for abstractions inside it; then `canvas_loadbangsubpatches` recurses into each sub-patch (never into an
abstraction, done already) and last sends `loadbang` to the canvas's own boxes that have a loadbang method, in list
order. So: every abstraction instance whole, in file order through the sub-patch tree; then the sub-patches' own
boxes, deepest first; then the canvas's own boxes. hvcc orders its `__hv_init` receivers by depth first
(`depth * 1000 - instance`, `control/hvinit.rs`), which differs as soon as a shallower canvas comes earlier in the
file than a deeper one in another branch, or an abstraction stands beside a sub-patch.

- **The canvas tree.** Every flattening fills `Patch::pd_canvases` (`pdparse.rs`, `pdtree.rs` `flatten_frame`): per
  sub-canvas id (node indices `id * SUB_BASE ..`), its parent, its box ordinal in the parent and whether it is an
  abstraction instance. `pdtree::load_with` tells an inlined instance from a sub-patch by where its `#X restore` came
  from: the abstraction's `#X obj` box, or a `#X restore` of the file. hvcc mode does not read the tree.
- **The order.** `hvinit::pd_canvas_ranks` runs the walk over the tree and ranks the canvases (each canvas's own
  boxes fire together); `hvinit::pd_init_order` sorts the init receivers by (canvas rank, node index). Both
  schedules call it: the static schedule (`plan.rs` `bmc_loadbangs`) and the run-time queue (`build_queue.rs`
  `bq_inits`). A GUI's init loadbang keeps the GUI's index (`desugar.rs`), so it fires at the GUI's place. A
  loadbang a library expansion made inside an object (`syn_origin` / the queue's origin map: an hvcc libs/pd body
  standing for a Pd class) sets that object up, which Pd does when it creates the object: every such one fires
  first, in its object's place (a `makenote` bang from the patch's loadbang then meets a built `makenote`). A node
  of no listed canvas (a flat patch; a node numbered past the last canvas) is the root's.
- **hvcc's priorities.** Pd's `loadbang` has no priority, so in the pd modes a `[loadbang N]` argument does not
  order it and the refusals of hvcc's rule (a priority text pdlang cannot read as hvcc, one inside a computed
  range, 1000 or more receives, a library loadbang at the user's depth) are not made. A user `[r __hv_init]` is
  still rewritten into a loadbang in every mode (`hvinit::lower_hv_init`) and fires at its place in the walk
  (vanilla Pd sends nothing to that name: a known pd-mode difference). hvcc mode is unchanged.

**Measured.** Release irdiffs `--all --base-tree`: hvcc mode
`differing=0`; libpd and pdlang mode 7 old rows each, every one a row whose init order changes (`census-<mode>.txt`,
from the opt-in test `lborder_census`: `f84_lb04` / `05` / `06` / `14`, two loadbangs one of which has an hvcc
priority argument, now in file order; `n49_loadbang_root_first` and `q49a_loadbang_three_depths`, an abstraction
beside a sub-patch; `g6_order_gap`, the gap docs/DESIGN-pd-ticks.md named), no lifted or moved row. **Tests.**
`control/lborder_tests.rs` (the walk on canvas trees, nesting both ways, a library loadbang first, the jp348 shape
loaded from files on the static schedule and the queue, hvcc's rule kept). The compliance suite's
`tests/cases/lborder.mk` (6 patches: `jp_root` with its two abstractions and host floats, an abstraction
in a sub-patch, a sub-patch in an abstraction, two instances in reverse file order, a `tgl` init beside a loadbang,
a `metro` in an instance on the queue): `exact` + `trace` (`jp_root`: `trace-value`, its printed `$0` numbers) vs
libpd in both pd modes, 24 of 24, each row's trace failing on the base.

## 100. Synchronous message loops of the OWL library (a design, steps S1, S2, S3, S4, S4h, S5 and S6 built)

Five OWL PatchLibrary patches stop at a synchronous message loop: a box whose output reaches the same box again
within one message, as Pd's nested method calls. This section says what each loop is, what Pd does with it, and how
the run-time queue is to lower it or say what in the patch it cannot bound. Measured on a release build of an earlier tree
in the container: `pdlang -fcompat=<mode> --host-receive-all -c <patch>.pd` and `pdlang dev queue-diag <patch>.pd
-fcompat=<mode> --host-receive-all --all` in each patch's folder, under `ulimit -v 8000000`. `dev queue-diag` must get the build's receive flags: without `--host-receive-all` it reports `queue: OK`
for Karl, whose `r` boxes are then inert.

### 100.1 The five loops

Objects are box ordinals in the canvas named (Pd's numbering, comments counted). "Pass" is `build_queue::bq_passes`:
pass 0 generates the flat program, pass 1 the memo program; `bq_finish` then runs the analyses on pass 0's targets.
A refusal raised while generating pass 0 stops the build before pass 1 runs.

| Patch, canvas | Loop boxes | Shape | Trip count, and what sets it | Refused in | First refusal, where |
|---|---|---|---|---|---|
| `Karl_bird_generator/laserdave-karl.pd`, `[pd lark]` | 9 `[metro 500]`; 14 `[f 0]`; 15 `[+ 1]` into 14's right inlet; 16 `[sel 17]` and 41 `[>=]`, both limits from 38 `[random 17]` -> 81 `[+ 2]`; 17 `[0(` into 14's left inlet; 41 -> 42 `[change]` -> 43 `[sel 1]` -> 55 `[random 2000]` -> 10 `[+ 1]` -> 69 `[/ 90]` -> 54 `[*]` -> 70 `[bang(` into 9's left inlet (the metro outputs at once, into 14) | B: two re-entries of `[f 0]` from its own fan-out, a reset and a metro restart, each before `[f 0]`'s last outlet call; both guarded by run-time state | at most 3 entries of `[f 0]` per tick (probe B, 100.2); set by `[sel 17]`'s run-time limit (2 to 18) and `[change]`'s last value | libpd, pdlang, hvcc | none: the pd modes since S4, hvcc mode since S4h; all three build and render (100.4). Before: pass 0, `QSim::send_inner` past `MAX_DEPTH`: `+` (node 1048591), "a synchronous message loop through `f` (node 1048590), entered 78 times"; hvcc mode `@hv __switchcase` (node 1048749), 20 times |
| `ChiptuneGroovebox/ChiptuneGroovebox_v2.pd`, `[pd OCTAVE]` / `[pd pitch]` | 1 `[inlet start]` -> 2 `[f]`; 9 `[+ 1]` into 2's right inlet; 2 -> 10 `[select 0 25 50 75 100 125 150 175 200 225]`; its case 225 -> 15 `[t b b]`: right 16 `[random 199]` -> 0 `[floatatom]` -> 2's left inlet, left -> 0 (bang) -> 2 | C: a counter re-seeded on its last case from `[random]` through a number box | 3 entries of `[f]` at the wrap (probe C); the re-entered value is 0 to 198, never the re-entering case 225 | libpd, pdlang (hvcc mode stops before, at `tabread~` in `[pd VoiceA]`, not yet lowered) | none since S3: both pd modes build and render (100.4). Before S3: pass 0: `+` (object 9), "a synchronous message loop through `f` (object 2), entered 43 times" (hvcc mode's queue-diag: 29) |
| `_Lich_Polysequencer/PolySequer.pd`, top level | 0 `[bng]` -> 66 `[t b b]`: right 73 `[0(` into 68's right inlet, left 118 `[8(` -> 67 `[until]` -> 68 `[i]` -> 72 `[+ 1]` into 68's right inlet; 68 -> 69 `[t b f]` -> 70 `[random 2]` -> 71 `[tabwrite stepSeq_01]` (index from 69); the same at 75-81, 89, 119 (`stepSeq_02`) and 82-88, 90, 120 (`stepSeq_03`) | E: a counted `until` whose body writes state cells (the counter, `random`'s seed, a table) | 8 per bang, the message box `[8(` | libpd, pdlang, hvcc | none: the pd modes since S2, hvcc mode since S4h (before it, the depth refusal at `random`: "a synchronous message loop through `until` ..., entered 36 times"); all three build and render (100.4). Before S2: both passes build; `bq_finish` -> `bq_delay_bounds`: a delay whose pending count the fixed point does not bound consults the timing rules, and the timing rules refused every plan whose loop writes a cell ("... is not reasoned over by the timing rules (the bounds on the messages each delay, pipe and metro keeps pending) analysis"). The delays are the seven `pipe` boxes (objects 3 and 4 of the three `[pd dbl-pipe]`, object 11 in `[pd swing]` / `[pd feel]`): no rule bounds them, with the loops' cells unknown or with the loops stepped over, so since S2 each keeps the capped pool (`-Wdelay-pool-cap`) |
| `FmDronePoly/Fmdronepoly.pd`, top level | 8 `[notein]` -> 33 `[poly 4 1]` -> 34 `[pack f f f]` -> 35 `[route 1 2 3 4]` -> 39-42 `[pd voice]` (each with `[line~]`, object 26 in it); hvcc mode expands `poly` into hvcc's `libs/pd/poly.pd`, whose `[pd NoteOn]` / `[pd NoteOff]` search the voices in a `[pd count]` loop that outputs from inside its body | F: a counted voice search whose body reaches the voices' control `line~` | at most 4 per note: `poly`'s first creation argument (hvcc's `$1`) | hvcc (the pd modes build: `poly.rs` lowers vanilla `poly` with no loop) | both passes build; `bq_finish` -> `bq_delay_bounds` -> `bounds::bounds_loop_refusal`: the loop body reaches the voices' `line~`, whose statements the pending-slot walk counts as enqueuing (probes `pmsgloop_polybare`, `[poly 4 1]` -> `[print]`, builds in hvcc mode; `pmsgloop_polyline`, the same into a `line~`, is refused) |
| `_Lich_Randelope/Randelope.pd`, `[pd sample&hold]` | 16 `[inlet C]` -> 7 `[tgl]` -> 8 `[metro 1]` -> 0 `[t b b]`: right 2 `[f 0]` -> 17 `[+ 1]` -> 20 `[mod 1]` into 2's right inlet and -> 3 `[select 0]` -> 5 `[s stop]`; 6 `[r stop]` -> 7 | D: a gate whose own first metro tick bangs its toggle off through a send / receive pair | 2 entries of `[tgl]` per gate (probe D); `[mod 1]` is always 0, so the second entry always stops the metro | libpd, pdlang (hvcc mode stops at `tabread~`, object 14, a reader of a table `tabwrite` writes; its loop builds since S4h) | none since S4: both pd modes build and render (100.4). Before S4: pass 0: `@hv __var` (node 6291625), "a synchronous message loop through `tgl` (node 4194311), entered 14 times" (hvcc mode's queue-diag: `==` (node 6291618), 22) |

Every refusal's `dev queue-diag --all` stops at it ("the refusal names no node to remove"). The trip counts in the
fourth column are what Pd does; the "entered N times" of a depth refusal is how far the simulator unrolled before
`MAX_DEPTH` (256 boxes), not a property of the patch. None of the five is the counter loop with a constant limit
that the item supposed: in B, C and D the stop depends on a value known only at run time, and E and F are already
built as a `QStmt::Loop` whose count is a constant the patch states, refused by an analysis after generation.

### 100.2 The shapes as probes, and what Pd does

Each shape is a hand-written probe (a spec written out by `tests/tools/mkprobe.py`, its host events generated by a
script), rendered by `tests/tools/plibpd.py --rows` in both pd modes (Pd's print trace, and pdlang's where it built)
and compiled in every mode. Rows with the same result in libpd and pdlang mode are one line.

| Probe | Shape | Pd 0.56-5 (libpd) | libpd / pdlang mode | hvcc mode |
|---|---|---|---|---|
| `pmsgloop_ctr` | A: a counter whose `[sel 5]` sends a constant `[0(` back into its hot inlet | 0 1 2 3 4 5 0 ... | builds; trace 112 / 112 line-exact | builds |
| `pmsgloop_karl` | B, limit from `[r lim]` | at the reset tick `0`, `1`, `4` (3 entries) | builds since S4 (`msgloop-karl-*`, the limit through a `[t f]`: exact, trace line-exact); before, refused: depth, `f` entered 85 times | builds since S4h (`msgloop-karl-hvcc`: exact, trace line-exact vs hvcc, which prints `5`, `4` at the first reset); before, refused: depth, 28 |
| `pmsgloop_karlk` | B, limits `[sel 3]` / `[>= 3]` in the patch | `0`, `1`, `3` at each reset | builds since S4 (`msgloop-karlk-*`: exact, trace line-exact); before, refused: `QUEUE_LOOP_REFUSAL` at a hidden `t` (object 19) | builds since S4h (`msgloop-karlk-hvcc`: exact, trace line-exact); before, refused: depth, `metro` 19 |
| `pmsgloop_chip` | C, `[select 0 4 8 12]`, `[random 9]` | at the wrap `6`, `6`, `12` (3 entries) | the queue refuses (depth, `f` 43); the build then drops `[r go]` with `-Wunsent-receive` and compiles a patch that prints nothing (trace 116 / 0) | queue-diag: depth, 29 |
| `pmsgloop_tgl` | D | one `tick` per gate, none for a 0 | builds since S4 (`msgloop-tgl-*`: exact, trace line-exact); before, refused: `QUEUE_LOOP_REFUSAL` at a hidden `t` (object 22) | builds since S4h (`msgloop-tgl-hvcc`: exact, trace line-exact); before, refused: depth, `tgl` 22 |
| `pmsgloop_until8` | E, with a `[metro 10]` -> `[pipe 35]` beside it | 8 table steps per bang | builds since S2 (`msgloop-until8-*`: exact, trace line-exact); before, refused: the timing rules text (as PolySequer) | builds since S4h (`msgloop-until8hv-hvcc`, the probe with `@hv_param` receives: exact, trace line-exact); before, refused: depth, `until` 40 |
| `pmsgloop_poly` | F, `[poly 4 1]` -> `[route]` -> `[del 5]` | voices 1..4, a steal | builds; trace 10 / 10 line-exact | refused: the pending-slot bound text (as FmDronePoly) |
| `pmsgloop_polyline`, `pmsgloop_polybare` | F into a `line~`; F into `[print]` only | (not rendered) | build | `polyline` refused as `poly`; `polybare` builds |
| `pmsgloop_ureent` | `[3(` -> `until` whose body sends `[2(` into the until's left inlet | `0 1 2 3 4` per bang | builds since S4 (`msgloop-ureent-*`: exact, trace line-exact); before, the queue refused (`QUEUE_LOOP_REFUSAL` at `@hv __if`, node 34) and the build dropped `[r go]`: trace 10 / 0 | builds since S4h (`msgloop-ureent-hvcc`: exact, trace line-exact); before, queue-diag: depth, `until` 16 |
| `pmsgloop_deep` | Pd's limit: `[f]` -> `[+ 1]` -> `[moses 600]` -> `[f]` (3 nested outlet calls a step), and the same to 300 | `done300: 300`; the 600 counter posts `error: stack overflow`, its `[moses]` right outlet never fires, and `last600: bang` (`[r go]`'s next connection) still prints | builds (a tail `QStmt::Loop`); since S5 (`msgloop-deep-*`) exact, trace line-exact; before, it printed `done600: 600`: trace 5 / 5, differing at line 0 | builds |

**Pd's limit.** `src/m_obj.c` :357-387, :572-583: every outlet call (`outlet_bang` ... `outlet_anything`) runs
`stackcount_add`, which counts nested outlet calls per thread and sets `overflow` at the 1000th (`STACKITER`). While
`overflow` is set, each outlet call posts `stack overflow` (`outlet_stackerror`, a `pd_error`) and delivers nothing;
`stackcount_release` clears it only when the count is back at 0, when the whole event has unwound. So past the limit
every remaining outlet call of the event is dropped, each with a post, while deliveries already under way inside an
outlet's connection loop (the next `pd_bang` of `[r go]`'s outlet) still happen: `pmsgloop_deep`'s trace. `until`'s
iterations are not nested (`src/x_connective.c` :1235-1251 loop over `outlet_bang`), so the limit never bounds an
`until`, only a loop through outlets.

### 100.3 The design, per shape

- **A (constant re-entry).** Lowered today: the re-entered constant folds `[sel]` to false on its second entry.
- **C (Chiptune): an interval fold.** The re-entry is dead because the value cannot match the case. QSim keeps an
  interval per local and cell value it generates (`random N`: the integers 0 to N - 1; `+ k`, `- k`, `* k`, `mod k`,
  `% k`, `clip`, `abs`, `i`, a constant; a number box or `f` passes its input's interval), and a `select` / `sel` /
  `route` case, `==`, `!=`, `<`, `>`, `moses` whose constant lies outside the input's interval folds to its other
  branch before the arm is generated (where the arms are made: `symvals.rs` `pd_sel1_q`, `qsim.rs` `switchcase`
  and the comparison primitives). Chiptune's `[select ... 225]` on 0..198 never takes the re-entering case, so the
  chain is 3 deep, as Pd's. Pass 0, `qsim.rs`; no analysis changes. Exact: it removes only dead code.
- **B (Karl), D (Randelope) and an `until` re-entered with a float: a re-entrant procedure.** No
  constant bounds these and the re-entry is not a tail call, so neither unrolling nor `QStmt::Loop` lowers them. Pd
  runs them as nested method calls; the queue is to do the same. Where `QSim::send_loop` today refuses (the widening
  retry recurs but `body_tail_recur_ok` fails: `QUEUE_LOOP_REFUSAL`; or the attempt passes `MAX_DEPTH` with a
  repeated key: `QUEUE_DEPTH_REFUSAL`), the header's widened body (its float atoms bound to locals, as the widening
  retry already makes it) becomes a procedure with those locals as parameters, and each re-entry a new statement
  `QStmt::CallSelf { proc, args }` (`queue.rs`). `queue_gen.rs` emits it as a call of the procedure's own LLVM
  function (`pfns` already holds each memo proc as a function). Object state lives in cells, so the nested call reads
  and changes the state Pd's nested method does (`[f]`'s value, `[change]`'s last value, the toggle, `until`'s count
  cell, whose nested `[2(` replaces the outer count as Pd's `x_count` does). Pass 0 and pass 1 make the same
  procedure (the widened body is generated flat, as a `Loop`'s is, and `share_plan` compares it).
  - The analyses see a body run a run-time number of times. Karl's and Randelope's bodies restart a metro (a
    `Clear` then a `Sched` of its one slot), which the pending-slot walk refuses today in any loop body. **One-slot
    rule** (`bounds.rs` `loop_body_queues`): a statement that replaces the only pending entry of its slot (a metro or
    `delay` re-arm, `Clear(d)` then `Sched(d)` on a one-slot delay; `LineSet` / `LineStop` on a control `line~`;
    `PdTimerSet`; `PdLineRamp` / `PdLineStop`) adds at most one pending delivery however many times the body runs,
    so a loop or procedure body holding only those, and synchronous statements, is accepted. A `pipe` (many slots)
    or a `Call` is not. The timing rules read cells: see E.
  - **Pd's depth limit, exactly.** A `stack` cell counts Pd's nested outlet calls: each `CallSelf` site adds the
    outlet calls on the path from the procedure's head to it (known when the site is generated) before the call and
    subtracts them after; a call that would reach 1000 sets an `overflow` cell and is not made. Every outlet call the
    generator emits after a `CallSelf` in the same event is guarded by `overflow` (posts `error: stack overflow`, a
    `Print` of Pd's console text, and sends nothing), and the target clears both cells on return. This reproduces
    `pmsgloop_deep`'s trace. The same counter is added to the tail `QStmt::Loop` (the outlet calls per iteration are
    known per `Recur` site), which today runs past Pd's limit (`done600: 600`).
  - **Native stack.** Each level is a native call; past Pd's limit there are at most 500 (a re-entry is at least two
    outlet calls). Measured (S4): `pdlang -fcompat=libpd --host-receive-all --target=thumbv7em-none-eabihf
    -mcpu=cortex-m4 -c msgloop-<row>.pd`, each procedure function's prologue read from `arm-none-eabi-objdump -d`
    (its `stmdb` / `push`, `vpush` and `sub sp`): 56 to 200 bytes a level over the four `msgloop` rows (Karl's 96
    and 56, Karl with constant limits 112, the toggle 144 and 200, the `until` 168). 500 levels of 200 bytes are 100 KB, more than OWL2's whole patch region
    below its stack top (`owl2.ld`: `_estack` at `PATCHRAM` + 80K, the patch's code and data below it), so the
    arm target caps the levels lower, with the same post (built: `--max-message-depth=<n>`, 128 by default for
    thumbv7em, the `message-depth` row of `docs/DESIGN-compat.md`). Measured again by the same method once S5's
    counting was built (its count local and tests are more live values): 224 to 456 bytes a level (Karl 224-240,
    Karl with constant limits 352, the toggle 256-456, the `until` 368, `msgloop-deept` 272), the same at 128 and
    at 1000 (only the limit's constant differs); at 128 at most 64 levels (a level is at least two outlet calls),
    so at most 64 x 456 B = 29 KB, and `msgloop-deept`'s 32 levels 8.7 KB. hvcc mode builds the same procedure (S4h); hvcc's recursion is unbounded C
    recursion, so it is to take the level cap with no post (a difference only where hvcc would overflow its stack;
    not built: hvcc mode accepts `--max-message-depth` and ignores it).
- **E (PolySequer): timing rules over a loop that writes cells.** The loop's count is a constant and its body
  schedules nothing, but it writes `[i]`'s cell, `random`'s seed and a table, and the timing rules were refused for
  every delay of the patch once any loop wrote any cell. Instead (built, S2): the cells a loop body writes (its
  `Store`, `StoreAt`, `Fill`, `SetBits`, `PdSeed`, `HvPhase`, `SetInc` targets, and the state a `random` draw
  advances) are unknown to the rules (`range.rs`'s interval facts, `rule_t.rs`, `t4.rs`, `pipebound.rs`, `bounds.rs`
  `timing_bound`), and the refusal stays only for a delay whose rule reads one of them, naming the box whose state
  the loop changes and the delay's box (100.5). In `bq_mkfn_domains` / `bq_delay_bounds` (`build_queue.rs`,
  `bounds.rs`).
- **F (FmDronePoly, hvcc mode): the one-slot rule.** The voice search's body reaches the voices' `line~` (`LineSet`),
  which replaces its ramp: the one-slot rule above accepts it, and a body that schedules a `delay` (the probe's
  `[del 5]`) too. A body with a many-slot timer would need the trip bound: the count is `poly`'s first argument,
  read where the header is widened (the counter's constant start, step and limit); not needed by these patches.
- **An `until` nothing stops.** Derived from the template, not run (it would hang the
  host): `expand::pd_until_tmpl` keeps the count in an f32 `[f]` decremented by `[- 1]` from -1 after a bang; at
  -16777216 the decrement rounds back to -16777216, so the count never reaches 0 and the built loop never ends in
  the audio callback. Pd's `until_bang` counts an `int` down from -1, about 2^32 iterations (past `INT_MIN`, undefined
  in C, which wraps in practice): Pd does not return for those 2^32 iterations either. In the pd modes a bang into an
  `until` whose body has no path to its right inlet (`until_bang2`) and no box that stops it is refused (100.5's text,
  built by S6); one with such a path, or a count, builds as before. hvcc mode keeps hvcc's `until`.
- **A receive dropped because the queue refused the patch** (`pmsgloop_chip`, `pmsgloop_ureent`): a patch with no
  timing class falls back to the static schedule, which keeps the host receive inert with `-Wunsent-receive` and
  compiles; Pd prints 116 and 10 lines where pdlang prints none. The warning (`plan.rs`, `UNSENT_RECEIVE`) names the
  queue's refusal in its parenthesis ("(the run-time control queue refuses this patch: <its refusal>), so it never
  fires", S6), so the user sees the loop.

### 100.4 Build steps

In order; S1, S3 and S6 are independent, S2 follows S1 (both edit `bounds.rs`), S4 follows S1 and S2, S5 follows
S4. Each is one change of its own; the rows are a new `tests/patches/msgloop/` family with
`tests/cases/msgloop.mk` (S1 creates them; later steps add rows), made from this section's probes.

- **S1 `loopslot`: the one-slot rule. Built.** `bounds::loop_body_queues` accepts a `QStmt::Loop` body whose
  every `Sched(d)` is preceded on its path, in the same iteration, by a `Clear(d)` with no other `Sched(d)` between
  (`bounds::slot_walk`: a `delay` / `metro` re-arm, a pd-mode `line`'s grain tick; a nested loop is walked from the
  state before it and from not clear), with `Clear`, `SetMs`, `SetSamples`, `LineSet`, `LineStop`, `PdTimerSet`,
  `PdLineRamp`, `PdLineInv`, `PdLineStop` and the synchronous statements; a `Sched` no `Clear` covers (a `pipe`), a
  `Flush`, a `Call` and an `ExtCall` are refused with the pending-slot text as before. Every iteration then leaves at
  most one message of each delay it schedules, so the loop leaves at most what one iteration leaves:
  `qsim::pend_walk_cap` walks a `Loop` body once as an optional branch, and `bounds::touches_delay` (the flush check)
  walks it. Unit tests `control/bounds_slot_tests.rs`. The family `tests/cases/msgloop.mk` (`msgloop-poly`,
  `msgloop-polyline`, `msgloop-polybare`: the probes `pmsgloop_poly` / `_polyline` / `_polybare` with
  `[r .. @hv_param]` receives) is exact with its trace line-exact in every mode, the `-hvcc` rows vs hvcc's own C.
  FmDronePoly builds in hvcc mode (`blockers.py --queue`: `stop: compiles`, `queue: OK`) and matches hvcc
  (`ci/run.sh plib`: MATCH, aN=inf, aW=inf); it is a plib gate patch with its inexact patch-level limits.
- **S2 `loopcells`: the timing rules over a loop that writes cells. Built.** `bounds::loop_writes` lists, per
  outermost `QStmt::Loop`, the cells its body writes (E above) and marks a body with a timed statement (`Sched`,
  `Clear`, `Flush`, `SetMs`, `SetSamples`, `LineSet`, `LineStop`, `PdTimerSet`, `PdLineRamp` / `PdLineInv` /
  `PdLineStop`, `PdVline`, `Call`, `ExtCall`). The timing rules (`build_queue::bq_timing_bound`) and Rule I's facts
  for the `makefilename` domains run on `bounds::loop_cells_unknown`'s copy of the plan: every `Let` that reads a
  written cell (a load, a table span over it, a `random` on its state) loads a cell past the plan's cells instead,
  added to the externally written cells, so every rule reads it as any value at any time, and each loop's carried
  locals are loaded from it after the loop. A bound proven there holds whatever the loops wrote. A delay no rule
  bounds there but one bounds with the loops stepped over (the rule read a written cell) is refused
  (`build_queue::bq_loop_cell_refusal`, the cause narrowed to the first loop and then the cell that alone defeats
  the rules), with 100.5's text naming the box that owns the cell (a value object's user box) and the delay's box; a
  delay neither bounds keeps the count's own path (a pool up to the cap, or the capped pool). A plan whose loop body
  holds a timed statement keeps today's refusal when a timing rule is consulted (the rules do not walk a loop body,
  and such a body changes what they count). A C external's outlet arm is not walked by either: the timing rules
  refuse a plan whose arm writes a cell or enqueues (`bounds::ext_arm_refusal`); Rule I's facts for the
  `makefilename` domains take the cells the arms write (`bounds::ext_arm_effects`, through nested arms) as
  externally written, any value at any time, as an arm's locals are, so a name the load makes from other values
  still folds (an ELSE `rescale` storing into an `[f]` beside a nameless `[s]` named at load). A box whose run-time
  input reads such a cell has an open domain and is refused by its own text. Refused naming the box: a recorded name
  input an arm reaches (`bounds::ext_arm_tab_read`; the domains read only recordings outside the arms), and an arm
  that enqueues, naming the external (the facts join each schedule's payload into its target and do not read an
  arm's). Unit tests `control/bounds/extarm_tests.rs` (the fixture `pfxacos` in that shape: built, the folded name
  carries the stored value; the stored cell into the `makefilename`: refused open; the outlet into it or into a
  `delay`: refused naming the box). Unit tests `control/loopcells_tests.rs` (a pd-mode `until` beside a loadbang metro
  into a `pipe` whose delay time is an `[f]`: accepted with a proven pool when the loop does not store into the
  `[f]`, refused naming `f` and `pipe` when it does) and `control/qloop_real_tests.rs`. Rows
  `msgloop-until8-libpd` / `-pdlang` (`pmsgloop_until8`, `[r rd @hv_param 0 7 0]`): exact, trace line-exact vs
  libpd; its `[pipe 35]` keeps the capped pool it has without the loop (`[r ck]` restarts the metro, so no rule
  bounds it). PolySequer builds in both pd modes and renders vs libpd (`tests/tools/plibpd.py`: silent on both sides
  under the library's events, trace 5 / 5 line-exact).
- **S3 `selrange`: the interval fold. Built.** `control/qrange.rs` (module doc). The sets are not state the
  simulator updates: a question about a value (`qrange::ask`) is answered from the statements already generated on
  the current path, read backward. A local's set is that of its `Let` (`random N`'s draw `0 .. N - 1` when the
  range `x_f` never changes, `+ - * mod %` over sets, `floor`, a constant), a `Load`'s is the value the last `Store`
  into the cell holds (joined over an `If` that stores on some paths; unknown past any other write of the cell), and
  a cell no message ever changes (`QSim::fixed_cell`: a `random`'s range fed only bangs, a binop's right operand fed
  only floats) holds its creation value. The statements before a point are the vector being generated and, through
  a stack of frames (`qrange::RFrame`), the caller's statements before a send generated into a fresh body
  (`QSim::loop_attempt`) and before an `If` arm the fold sites make (`QSim::arm`); a widened loop's body (a
  `QStmt::Loop`, or a pd-mode `until`'s) reads nothing before it, since it runs again after its own statements
  changed the cells. Folded where the arms are made, only on a set of more than one value (a constant loaded back
  from a cell keeps its run-time test, as the counted loops expect): a `select` / `route` case no value can have
  (`QSim::switch_at`), a comparison with one outcome (`QSim::bin`, so `moses`' `>=`), a `__if` that is always true,
  and a pd-mode one-argument `sel` (`symvals.rs` `pd_sel1_q`). Pass 1: a proc's body does not follow its caller's
  statements, so each question it asks about the code before it is answered at the call site and recorded with the
  proc; a send reuses a proc whose recorded answers are the same there, and a proc regenerated with other answers
  whose body is the same is the existing one (rolled back), so `share_plan`'s check against the flat program holds
  and procs are shared as before wherever no fold differs. Unit tests `control/qrange_tests.rs`. The family
  `tests/cases/msgfold.mk` (`msgfold-chip`, the probe `pmsgloop_chip` with an `[r go @hv_param]` receive) is exact
  with its trace line-exact in every mode (`-hvcc` vs hvcc's own C). ChiptuneGroovebox_v2 builds in both pd modes
  and matches libpd (`tests/tools/plibpd.py`: 160.85 dB, trace 729 / 729 line-exact); hvcc mode stops before, at
  `tabwrite~` with a delay line in a signal sub-patch, and `adc~`. Elsewhere in the irdiff rows the fold changes
  only FascinationMachineI's code in the pd modes: `[int]`'s sign test (`libs/pd/int.pd`'s `[> 0]`) in
  `pingpong2vd~`, fed 1 .. 8 by `[mod 8]` -> `[+ 1]`, always takes its `floor` branch (`fmpd-gate`: inf).
- **S4 `reentry`: the re-entrant procedure. Built (the pd modes).** `QStmt::Reentrant { params, body }` runs
  `body` once with its parameters, and `QStmt::CallSelf { proc, args }` inside it runs it again, nested (`proc`
  counts the enclosing procedures out, 0 the innermost); `queue_gen.rs` lowers each procedure to an internal
  function `pdlang_q_r<n>(base, ctx, ts, float x params)`, called at the statement and at each `CallSelf`, so a
  nested run's locals are its own, and the reference machine (`queue.rs`) restores the caller's locals after a
  nested run. In `QSim::send_loop` every re-entry of a widened header is generated as a `CallSelf` naming the
  header's generation id (`ActiveKey::gid`, from `REENTRY_GID`); when the body is complete
  (`qsim::reentry_close`) a re-entry in tail position (as `body_tail_recur_ok` decides) becomes the `Recur` of a
  loop, any other a nested call, so a header whose re-entries are all tail calls forms the same `QStmt::Loop` as
  before and one with another forms a procedure (wrapping that loop when it keeps a tail `Recur`: the `until`
  re-entered with a float). Where the widened attempt fails because a re-entry carries other float atoms (Karl's
  constant `[0(` back into the widened `[f]`, unrolled until `MAX_DEPTH`), a third attempt takes a re-entry that
  differs from the header only in its float atoms as a nested call too (`ActiveKey::abs_hdr`); the loop path's
  rollback keeps a run-time table's cells and a `random`'s state cells an attempt reached (keyed by name and node,
  `QSim::loop_rollback_keyed`), which Randelope's `tabwrite` and Karl's two `random`s allocate. A procedure that
  calls itself on every path (`qsim::reenters_always`, an unconditional feedback loop) keeps the refusal it had, as
  does a loop whose body leaves more pending messages the more it runs (a `pipe`: the pending-slot text). In pass
  1 a memo proc holding a procedure is never reused (`QMemo::reent`): which box of the loop becomes the procedure
  depends on the headers active where the send is generated, and pass 0 regenerates each send there. The analyses
  read a procedure as a loop body: the one-slot rule (`bounds::loop_body_queues`, `slot_walk`: a `CallSelf` may
  leave a message of each delay pending), `bounds::loop_writes` and `loop_cells_unknown`, `qsim::pend_walk_cap`
  (after a procedure each delay it schedules holds at most the walk's count or one), and `qrange` (a parameter is
  any value, a `CallSelf` may write any cell). hvcc mode kept its refusals until S4h. Unit tests
  `control/reentry_tests.rs`; `qsize_causes_tests.rs`' non-tail counter and `random` redraw loops now build in the
  pd modes (a `pipe` in the redraw loop keeps its refusal there). Rows `msgloop-karl`, `msgloop-karlk`,
  `msgloop-tgl`, `msgloop-ureent` (`-libpd` / `-pdlang`, 100.2's probes with `@hv_param` receives; Karl's limit
  through a `[t f]`, as a host receive into a one-argument `sel`'s right inlet takes any message): exact, trace
  line-exact vs libpd. Karl (`laserdave-karl.pd`) builds in both pd modes and matches libpd (`tests/tools/plibpd.py`:
  inf dB, audible, trace 0 / 0); Randelope builds and renders silent on both sides under no events, trace 12 / 12
  line-exact. The thumbv7em frame: 100.3's "Native stack".
- **S4h `hvloop`: the same in hvcc mode. Built.** hvcc mode expands the loops' boxes into hvcc's own abstractions
  (`libs/pd/metro.pd`, `tgl.pd`, `until.pd`, `random.pd`), and hvcc's C runs them as plain recursion, each outlet a
  direct call: the procedure S4 builds is what that C does. `QSim::send_loop` runs S4's path in every mode: a
  widened header's re-entries are `CallSelf`s, the third (abs-matching) attempt, and the keyed rollback of a run-time
  table's and a `random`'s cells. Two changes make hvcc's abstractions fit it. (1) The keyed rollback in hvcc mode
  also keeps the delivery targets an attempt made (`QSim::target`, keyed by delay and message shape): hvcc's
  `metro.pd` schedules its `__delay` from inside the loop it restarts, so the exact attempt made the target and the
  rollback refused before; the pd modes keep the rollback they had. (2) The one-slot rule reads a procedure's body
  from where it is entered (`bounds::reentrant_body_one_slot`, `entry_walk`): the header of Karl's and the toggle's
  loop is `metro.pd`'s `[t a a]`, which schedules the next tick before it outputs, re-entered through the metro's
  `clear`, so its body starts with a `Sched` no `Clear` covers. That `Sched` adds one message to what the code before
  the procedure left, as the same statement outside a procedure does (the pending walk counts it there); each nested
  call must then be made with nothing of the delay pending, and no `Sched` may follow it uncovered. A body the rule
  accepted before is accepted as before. hvcc's `until.pd` (a `[spigot]` recursion) forms its loop through the
  widening retry as the pd modes' `until` template does through `pd_until_node`, so it needs no head of its own.
  Rows `msgloop-karl-hvcc`, `-karlk-hvcc`, `-tgl-hvcc`, `-ureent-hvcc` and `msgloop-until8hv-hvcc` (the until8
  probe with its `[r go]` and `[r ck]` as `@hv_param` receives, which hvcc's build takes host events into): exact,
  trace line-exact vs hvcc's C, and their wasm32 / thumbv7em rows. Karl and PolySequer build in hvcc mode and match
  hvcc (`ci/run.sh plib`: Karl MATCH, aN=inf, aW=inf; PolySequer MATCH-SILENT, hvcc's render silent under the
  library's events); both are plib gate patches with their inexact patch-level limits. Randelope's loop builds too;
  it stops at its `tabread~` of a table `tabwrite` writes, with or without the `[% 1] -> [tabread~]` edge. The
  irdiffs vs the base: hvcc mode differs only on the five rows that newly compile; libpd and pdlang modes identical.
  An unconditional re-entry (an `until` whose body always sends a float back into it) builds in hvcc mode as it does
  in the pd modes and recurses without end at run time, as hvcc's C does; S5's cap is to bound it. Unit tests
  `control/reentry_tests.rs` (the hvcc shapes; the Karl counter and the nested `until` on the reference machine).
- **S5 `stackiter`: Pd's 1000-call limit. Built (the pd modes).** The generation counts Pd's outlet calls: in the
  pd modes each `QSim::emit` from one user box into another (a library expansion's boxes are one box), or out of a
  user box's unconnected outlet, is one, and so is each sub-patch `inlet` / `outlet` box a connection passes (they
  are inlined away; counted by canvas depth, `QSim::sub_crossings`); the count of those active on the path, from the
  event's first emit, is what Pd's `stackcount` holds there while no loop has nested. A widened header whose re-entries are nested in
  outlet calls made since it was entered (`ActiveKey::nests`; every widened header outside an `until`, and an
  `until` re-entered with a float, which is generated again) carries a count local (`ActiveKey::sd`): one more
  parameter of its `Reentrant`, one more carried local of its `Loop`, 0 on the first run (or the enclosing header's
  value), and each re-entry passes it grown by the outlet calls on its path (3 a step in `pmsgloop_deep`). Each
  outlet call generated inside such a body, and after it in the same event, is an `If` on Pd's `overflow` cell (a
  plain cell, `QSim::ovf`) and, inside, on `sd + calls >= 1000`: the failing arm sets `overflow` and prints
  Pd's `error: stack overflow`, the other delivers; the event's first emit clears `overflow` when it returns. So the
  failing call falls where Pd's does, every later outlet call of the event posts once, and deliveries already
  under way in an outlet's connection loop still happen. No new statement: `Let`, `Store`, `If` and `Print`, which
  `queue.rs`'s reference machine and `queue_gen.rs` already run (H1: they agree, the unit tests on the machine
  and the rows on the IR). A loop whose iterations are not nested keeps no count, whatever its trip count: a
  pd-mode `until`'s `spigot` re-enters after the body's outlet calls returned (Pd's `until_bang` loops over
  `outlet_bang`), so a counted `until` of 2000 runs whole and its IR is as before. Pass 1's memo key holds whether
  `overflow` may be set, and a proc whose generation formed a counting loop is not reused (its tests hold the
  depths of its call site); in the pd modes pass 1 binds a header message's floats where its memo found the
  re-entry first, as pass 0 does, so a procedure re-entered with a run-time float matches the flat program. A
  procedure that re-enters on every path builds in the pd modes (Pd's limit ends it); hvcc mode keeps its
  refusals and IR (hvcc's C recursion has no limit). Not counted as Pd counts them: a connection out of one
  sub-patch into a sibling at the same depth (2 calls, counted 0), a sub-patch `outlet` feeding several boxes (one
  call, counted and posted once per box), and an unconnected outlet of a library expansion (none). Unit tests `control/stackiter_tests.rs`
  (a tail loop and a procedure past the limit, a re-entry that never stops, the counted `until`) and
  `qsize_causes_tests.rs`' unbounded feedback loop. Rows `msgloop-deep` (100.2's probe), `msgloop-deept` (the
  counter through a `[t b f f]` whose unconnected left outlet is called after each nested run: 252 posts, and the
  stored count 248 read back), `msgloop-deepn` (no stop: one post, the count 498) and `msgloop-subcnt` (hvcc's
  `poly.pd` count in a `[pd count]` sub-patch, a host count of 400 stopped at the limit, where its `inlet` and
  `outlet` boxes move the stop by a step), `-libpd` / `-pdlang`: exact, trace line-exact vs libpd. The
  limit is a build setting (built): `--max-message-depth=<n>`, 1..1000, a thread-local the public driver sets around
  each build (`with_max_message_depth`, read by `QSim::outlet_guard`; `ControlPlan::build` carries it onto its own
  thread), Pd's 1000 by default and 128 for thumbv7em (100.3 "Native stack"; the `message-depth` row of
  `docs/DESIGN-compat.md`); at a lower limit the same rule stops the loop at that count (`stackiter_tests.rs`
  `max_message_depth_moves_the_limit`, at 128 and 65), and the IR differs from the default's only in the test's
  constant (`driver/msgdepth_tests.rs`). The render commands and `dev queue-diag` build at 1000. Not built: hvcc
  mode's cap with no post (hvcc mode accepts the flag and ignores it).
- **S6 `loopdiag`: the refusal texts of 100.5. Built.** The loop texts name the patch's boxes. `QSim::loop_refusal`
  (`QUEUE_LOOP_REFUSAL`, hvcc mode's unbounded re-entry: `` `+` (node 3): its output reaches it again through `f`
  (node 2) before it has finished, a synchronous message loop the run-time control queue cannot build ... ``) names
  the user box of the header (a library box's user object, `origin`) and the user box whose send re-entered it last
  (`ActiveKey::back`); `QSim::depth_refusal` names the user box entered most often on the send path (an expansion's
  boxes in a row are one entry) and the nearest other user box before its last entry, `... and pdlang cannot bound how
  often (a synchronous message loop): the run-time control queue's message chain is nested more than 256 boxes deep
  here`, with no count (msgloop-karlk with a `[pipe 5]` in its loop, the pd modes: `metro` re-entered through
  `[bang(`); the driver prints each `(node N)` as the box's `object N` in its canvas. `LOOP_ANALYSIS_REFUSAL` says
  what the patch does, `a counted loop's body sends into a box whose pending messages (a `pipe`, `delay` or `metro`)
  or state pdlang cannot bound in a loop: it bounds <what> only outside a loop`, each caller's analysis name mapped
  to what it bounds by `sim.rs`' `LOOP_ANALYSIS_WHAT`. In the pd modes a bang that reaches a pd-mode `until`'s `[-1(`
  (`expand::pd_until_tmpl`) is refused when nothing can stop the loop (`QSim::pd_until_unstopped`: no message out of
  the expansion's boxes reaches its `[0(` stop through connections and `s` / `r` buses, and no box on the way sends
  to a run-time name or is a GUI), with 100.5's text; hvcc mode is unchanged. A patch whose queue refusal leaves its
  host receive inert says so in `-Wunsent-receive` (`plan.rs` `unsent_queue_refuses`; a patch with no other control,
  as `msgloop-unstop`, gets a plan holding only that warning). The driver's `message-loop` code holds the new texts
  (`codes.rs`). `blockers.py --queue --bin "<pdlang> --host-receive-all"` shows the until's and the pipe's
  texts on the two probes in the pd modes (hvcc mode: an internal error); the five library patches
  compile in every mode as at the base. Unit tests `control/qsize_causes_tests.rs` (each text on a shape that reaches
  it, a scan of every loop text for `node `, `analysis`, `.rs`, `@hv`, the unstopped `until` refused in the pd modes
  and built with a count, a `[sel]` stop, a `[bang(` stop and a stop through a send). Rows `msgloop-unstop` and
  `msgloop-pipe` (`-libpd` / `-pdlang`, `warned` on the warning's new text). The `QUEUE_LOOP_REFUSAL` text is
  pinned on an hvcc-mode shape only: no pd-mode shape was found that reaches it (the pd modes build every re-entry
  since S4 / S5); the depth text is reached in every mode. Not built: 100.5's PolySequer and FmDronePoly wanted
  texts (both patches build; the first needs `QStmt::Loop` to carry its header's node) and 100.3's arm-target cap.

### 100.5 Refusal texts that name Rust files or internal nodes

Each loop refusal of these patches, and the text it should have (an object is named by its ordinal, box text and
canvas, as the driver's `note: object N is [...]` line already does; the cause first):

| Patch, mode | Today | Wanted |
|---|---|---|
| PolySequer, pd modes | none since S2: it compiles (no delay's rule reads a cell its loops write). Before S2: `a run-time queue loop (a bounded synchronous message loop) is not reasoned over by the timing rules (the bounds on the messages each delay, pipe and metro keeps pending) analysis`, which S2 keeps for a loop body with a timed statement | built by S2, where a delay's rule reads a cell a loop writes: `` `f` (object 5): a counted loop changes this box's state each time round, and the time of the messages `pipe` (object 10) keeps pending depends on it, which pdlang cannot bound `` (`loopcells_tests.rs`; with no box owning the cell, a table's points: `` `pipe` (object 10): the time of the messages this box keeps pending depends on a table or state that a counted loop changes each time round, ... ``). Wanted still: the loop's box first, `` `until` (object 67): this counted loop changes `i` (object 68) ... ``, which needs `QStmt::Loop` to carry its header's node (`queue.rs`, `qsim.rs` `send_loop`) |
| FmDronePoly, hvcc | none since S1: it compiles and matches hvcc. Before S1: `` `notein` (object 8): a MIDI input object ... does not lower ...; the run-time control queue refuses it: control: a run-time queue loop ... is not reasoned over by the pending-slot bound (how many messages each delay keeps pending) analysis ``, the text S1 keeps for a loop body it still refuses (a `pipe`, a `Flush`, a `Call`) | for such a body: `` `poly 4 1` (object 33): hvcc's `poly` searches its 4 voices in a loop that starts `<box>` (object N in [pd voice]) each time round, a timed message pdlang cannot bound in a loop `` |
| Karl, pd modes | none since S4: it compiles and matches libpd. Before S4: `` `float` (node 1): value computation is not modelled by the static loadbang schedule; the run-time control queue refuses it: control: `+` (node 1048591): the run-time control queue's message chain is nested more than 256 boxes deep here: a synchronous message loop through `f` (node 1048590), entered 78 times, that the queue cannot bound `` | `` `f 0` (object 14 in [pd lark]): its output reaches it again (through `[0(` object 17 and `[bang(` object 70) before it has finished, and how often depends on values known only at run time (`sel 17`'s right inlet, `change`); pdlang cannot lower this loop yet `` (gone after S4) |
| Karl, hvcc | the same with `` `@hv __switchcase` (node 1048749) ``, "entered 20 times" | the same as the pd modes |
| Chiptune, pd modes | none since S3: it compiles and matches libpd. Before S3: `` `+` (object 9): ... a synchronous message loop through `f` (object 2), entered 43 times, that the queue cannot bound `` (queue-diag: nodes 6291465, 40894674, 6291458) | `` `f` (object 2 in [pd OCTAVE] / [pd pitch]): its output reaches it again through `random 199` (object 16) and the number box (object 0) ... `` for a loop the fold does not bound |
| Randelope, pd modes | none since S4: it compiles and renders as libpd. Before S4: `` `@hv __var` (node 6291625): ... a synchronous message loop through `tgl` (node 4194311), entered 14 times, that the queue cannot bound (inside `tgl`, node 4194311) `` | `` `tgl` (object 7 in [pd sample&hold]): its output reaches it again through `s stop` (object 5) and `r stop` (object 6) ... `` (gone after S4) |
| probes `karlk`, `tgl`, `ureent` | pd modes: none since S4 (they compile). Before S4, and hvcc mode's `QUEUE_LOOP_REFUSAL` still: `` `t` (object 19) `` / `` `@hv __if` (node 34) ``: `a synchronous message loop through this box ... that is not a bounded tail loop` (the box is one pdlang added) | the user box the loop re-enters (`f`, `tgl`, `until`) with the box that sends it back (gone after S4) |
| an unstopped `until` | builds, never ends at run time (100.3) | `` `until` (object N): a bang starts a loop that nothing in the patch stops (no path reaches its right inlet); Pd runs it about 4 billion times, which stops the audio; send it a count, or connect a stop to its right inlet `` |

The "Today" column is what the texts read before S6. The depth text's "node" names came from `QSim::depth_refusal`
(`qsim.rs`), which printed `Node::index` (canvas id times `SUB_BASE` plus the ordinal, or a hidden node a desugar or
expansion pass added); since S6 it and the loop text name a library or value box's expansion by its user object, which
the driver prints as `object N` in its canvas (a box a desugar pass adds, which has no user object, the driver prints
as `a box the compiler adds`). The static-route preface (`` `float` (node 1): value computation is not
modelled ... ``) came before the cause in Karl, the order the wanted texts reverse; Karl builds.

### 100.6 Further points

- **The PatchLibrary depth cause** (PolySequer, Chiptune, Karl, FmDronePoly): measured here (100.1), with Randelope.
  None is a deep counter: B, C, D are short loops whose bound is run-time state, E and F are built loops an
  analysis refuses.
- **A float re-entering `until`'s left inlet from its body:** measured (`pmsgloop_ureent`: Pd prints `0 1 2 3 4`,
  the nested count replacing the outer one). Built by S4's procedure, which keeps the count in the same cell
  (`msgloop-ureent-*`: exact, trace line-exact in both pd modes).
- **A bang into an `until` nothing stops:** derived (100.3: the f32 count sticks at -16777216, an endless loop;
  Pd's about 2^32 iterations), not run. Settled by S6's refusal.
- **hvcc mode's `until` internal error:** not touched here.

## 101. A name bound by a table and receives, libpd / pdlang mode

Pd 0.56-5 keeps one bind list per name (`pd_bind`, `src/m_pd.c` at f009fd8d 129-158): a new binding goes at its
head, and `bindlist_list` / `bindlist_anything` (101-115) deliver from the head, so the object bound last gets a
message first. A `table` / `array define` binds its name when its box is created (`table_donew`, `src/g_array.c`
1249), an `#X array` when its record is read inside its graph (180, 349, 508), a `receive` when it is created
(`src/x_connective.c` 352). So a message sent to a name that a table and receives share (a `;` part, `[s NAME]`,
`[send NAME]`) reaches the receives created
after the table, then the table's `garray` method (section 91: a list's `garray_list`, `const`), then the receives
created before it. A float, a bang or a symbol writes nothing (`garray_list`, 1072-1095, returns on fewer than two
atoms; `pd_defaultfloat` / `pd_defaultbang` call it with one or none), so only the receives see it.

1. **The table's place** (`plan.rs` `pd_table_bind_serial`): a `table NAME` / `array define NAME` box's creation
   serial (`pd_bind_serial`, the creation order the receives' bus order already follows). An `#X array`
   has no node; its graph canvas's box takes its serial at the graph's `#X restore`, just after the array, and a graph
   holds no other box, so that serial orders the array against every receive. `Patch::arrays` holds no canvas, so an
   array is matched to its graph by order: the root file's sub-canvases that created no box (no node and no
   `Patch::nesting` entry in their range; a later pass that drops a box keeps its `nesting` entry, as MelSputter's
   emptied `[pd dbl-pipe]` showed), in canvas-id (header) order, one array each.
2. **The split** (`plan.rs` `pd_table_bind_split`): how many of the name's receivers, in bus order (newest first),
   were created after the table. The run-time queue (`qsim.rs` `send_to_name`, each receive keyed at its expansion's
   user object as the bus sort is) and the static schedule (`sim.rs`, the `s` arm) emit those receivers, then the
   table's write by the rules of section 91 (unchanged: a loadbang list of constants folds into the
   table, a list into run-time cells writes them, `const`), then the rest.
3. **A read before a fold.** A receive that runs before a loadbang list's fold and reads the table with a constant
   index reads the contents as they are then (`qsim.rs` `pd_tab_q_at`: while the loadbang chain is generated, a
   list-filled table's constant read is the current contents, not the run-time copy), so the later fold does not
   change what it saw. A read with a run-time index there still takes the run-time copy and refuses the later fold
   (`PD_TABLIST_READ_REFUSAL`).
4. **Still refused** (`PD_TABLIST_ORDER_REFUSAL`): a write to a shared name whose table's place is not known, an
   `#X array` the order match cannot place (a graph of two arrays, an empty `[pd]` sub-patch beside it, a patch read
   flat). hvcc mode is unchanged (its `table` has no receiver).
5. **Tests.** `control/tabbind_tests.rs` (both orders at load and at run time on the reference machine, a float, the
   array's place, the refused shape); the suite's `tests/cases/tabbind.mk`: load-time lists in both creation orders
   (`tabbind-loadfold` is MelSputter.pd's folded shape), run-time lists into cells, run-time floats and a bang, two
   receives around a table, each exact and trace line-exact vs libpd in both pd modes. A signal reader (`tabread~`)
   over a table only lists write is not lowered (the lowering's rule), so the rows that play the table make it cells
   with an unfed `[const 0(` into the same send.

## 102. A run-time `normalize` of a table, libpd / pdlang mode

Pd's `garray_normalize` (`src/g_array.c` ~1036 at f009fd8d, registered with one `A_DEFFLOAT`): a factor `f <= 0` is 1;
`maxv` is the largest `|point|`, each point read as a double (`if (v > maxv) maxv = v; if (-v > maxv) maxv = -v;`, so a
NaN point is skipped); when `maxv > 0`, every point is multiplied by the double `renormer = f / maxv` and stored back
as a float, else the points stay. `prims.rs` `pd_garray_normalize` is that rule; the load-time fold
(`lower/unit/garrfold.rs`, docs/DESIGN-block-unit.md "A table resized at load") calls it too. A `normalize` sent at
load before a clock is folded there; one a clock, a host receive or a run-time box sends (OWL PatchLibrary's
complexoscV2/buchla_sweep_u.pd: `[loadbang] -> [delay 10] -> [; waveform1 normalize 1(`) reaches the queue.

1. **Which tables are cells.** A `[normalize ...(` message box into a table's `[s NAME]` (a `;` part is one, after
   `lower_pd_sends`) is a cell writer as a `[const ...(` box is (`pd_const_sender`, its first atom `const` or
   `normalize`): the table is in `pd_const_tables` and `pd_mtab_init` (its load-time points, the folded `sinesum`'s
   when the fold ran), and the patch builds on the run-time queue (section 91, item 1).
2. **The statement.** `qsim.rs` `pd_normalize_q`, from `pd_garray_method_q`: with no argument or one float, into cells,
   `QStmt::Normalize { base, len, f }`, `f` a `QV` as `Fill`'s value: a constant after Pd's `f <= 0` -> 1, or a
   run-time value (a `$1` from a host receive, `[r nf] -> [; tq normalize $1(` or `[normalize $1( -> [s tq]`) on which
   that rule runs at message time. `queue.rs` reads the value and runs `pd_garray_normalize` on the cells;
   `queue_gen.rs` `mtab_normalize` emits, for a run-time factor, an ordered `f <= 0` select of 1 (a NaN factor stays
   NaN, as in Pd) widened to double, then one loop that takes the max in double with Pd's two ordered compares and,
   when it is above 0, a second loop that widens each point, multiplies it by the double `f / max` and truncates it
   back (no fast-math flag; always double, `-fprecision=single` too); a constant factor's IR is the one it always was.
   Every walker reads it as a `Fill` (a write of the whole span: `bounds.rs` `body_writes` / `bad_stmt`, `range.rs`
   `store_at_cells`; `build_queue.rs` maps its value as `Fill`'s).
   Every plain host receive also takes a bang, which the queue passes on as one bang atom, so `[normalize $1(` sees a
   bang as its factor: Pd's `binbuf_eval` (`src/m_binbuf.c` ~733) posts `$1: argument number out of range` and uses
   0, so the queue pushes that `error` print and normalizes with factor 1. A literal `normalize bang` (Pd: "Bad
   arguments", the points unchanged) reaches the method the same way, so a patch holding one keeps the refusal.
3. **At load.** A `normalize` on the loadbang chain into a table that is no cells (a `[r x] -> [s NAME]` relay), before
   any read of it, folds into the queue's copy of the table (`tab_defs`), as a load-time `const` does (a constant
   factor only); the static loadbang schedule (`sim.rs`) scales its own copy of the table so too.
4. **What is refused**, by name, in both pd modes: a factor other than one float (a symbol, a second atom, a literal
   `bang`: `pd_normalize_arg_refusal`, "a `normalize` message sent to table `tl` (Pd's garray method ...) with a factor
   other than one float (a symbol, a second atom) ..."); a run-time `normalize` into a table that is no cells (a
   relay), or that `array size` or the host resizes (`pd_garray_method_refusal`). A table nothing reads takes it as nothing. A `sinesum` /
   `cosinesum` keeps its refusal (Pd resizes the table to N + 3 at message time); one whose N is no power of two says
   why: Pd rounds N down and posts "rounding to M points" to the console, a line the print trace would hold
   (`pd_garray_refusal_of`, `pd_garray_round_refusal`). hvcc mode is unchanged.
5. **Tests.** `control/constmsg_tests.rs` (the rule itself; a `Normalize` on the queue and the reads after it for
   factors 0.5, none, 0, -2, 3; a run-time factor through a `;` part and an `[s tq]` relay, the cells after host floats
   0.5, 2, 0, -3 and after a host bang with its post; the load-time relay; the refused factors; the rounding text on
   the queue and the static schedule), `lower/unit/loadfix_tests.rs` (a load-time `sinesum` and a clock- or
   host-fired `normalize`: the fold keeps the box and the IR holds the scale loop; the load-time rounding refusal), `lower/eval/tabrecv_written_tests.rs`
   (a load-time `normalize` before a `const` into a `tabreceive~` table, in Pd's connection order). The suite's
   `tests/cases/garrrt.mk`: `normalize 0.5` 5 ms after load, `normalize` with no argument behind an `[r pin]`, and a
   run-time `tabwrite` then two `normalize`s with a read after each, and the host floats 0.5, 2, 0, -3 as the factor
   of a `;` part (`garrrt_host`) and of an `[s tq]` relay (`garrrt_relay`), a read after each, `exact` + `trace` vs
   libpd in both pd modes.
   buchla_sweep_u.pd compiles in both pd modes and renders inf dB, its trace line-exact, vs libpd (`tests/tools/plibpd.py`).

## 103. `list store`, `list split`'s point and a `list` fed back, libpd / pdlang mode, static loadbang schedule

hvcc's `__list` (HvControlList.c) keeps pointers into its stored message, so hvcc mode refuses each shape where its C
reads past a message, writes before the stored list or frees a buffer a kept symbol lives in (sections 12 and 20). Pd's
list objects copy atoms in and out (src/x_list.c `alist_*`), so in the pd modes the static loadbang schedule
(`sim.rs` `Sim::pd_list_store`, `Sim::list_msg`) runs Pd's methods instead:

1. **`list store` inlet 0** (`list_store_setup`): a bang, a float, a `symbol` and a list are `list_store_list`, the
   message's atoms then the stored ones out of outlet 0. `get` and `delete` take `A_FLOAT, A_DEFFLOAT` and `send`
   `A_SYMBOL`: a missing or non-float index, a symbol count or a float name is `pd_typedmess`'s post (src/m_class.c
   `badarg`: "bad arguments for message 'get' to object 'list store'"), nothing done. `get onset count`: a count of 0
   is 1, a negative one runs to the end; a range outside the list bangs outlet 1. `set` / `insert` read their index
   with `atom_getfloat` (a symbol is 0); `set` at an index outside the list, `insert` at a negative one and `delete` at
   one outside it post Pd's "list_store_set: index -1 out of range" (`_insert`, `_delete`), the list unchanged; `set`
   overwrites up to the list's end, `insert` past the end appends, `delete`'s count of 0 is 1 and a negative or too
   large one runs to the end; `append` / `prepend` take every argument. Any other selector is Pd's "list store: no
   method for 'foo'" post. Each post is an `error` print of the trace (`Sim::pd_error_post`); a scheduled dispatch
   that would post keeps a refusal.
2. **`send NAME`** is Pd's `pd_list` to what the name is bound to, at once: each receive of the name sends the stored
   list on in the order a `send` object's message reaches them, so a receive may feed any object (`[r foo] -> [+ 1]`).
   A name nothing is bound to posts "foo: no such object". A name a table or another box may be bound to (any box but
   a `send` whose first argument is the name: a `value`, a `catch~`, ...) is refused by name, as is a `send` a
   scheduled dispatch reaches unless the lifted build routes sends there (a `[delay] -> [send foo(` is folded at the
   delay's instant). The timed path delivers the same way, in the send's instant (`Sim::pd_list_store_send`); hvcc
   mode keeps section 20's deferred print-only delivery there. A store whose outlets reach nothing is observed
   through its `send` names: `observable_values` follows each `[send NAME(` box into its inlet 0
   (`msg::pd_list_store_send_names`) to the receives of NAME, so the store is lowered when they reach a `print`.
3. **`list split`'s right inlet** is Pd's float inlet (`floatinlet_new`): a float, or a list of one float, sets the
   point; anything else is `inlet_wrong`'s post ("inlet: expected 'float' but got 'symbol'") and keeps the point.
4. **A message back into a `list` object while its output propagates** (`[list append] -> [t a a]` into its own right
   inlet) is an ordinary message: Pd copies the stored list into the outgoing one first (`list_append_list`).

**On the run-time queue** (`qsim.rs` `QSim::pd_list_store_q`) a pd-mode `@hv __list store` is lowered when only
message boxes of constant atoms (no `$` argument, `,` or `;`) feed its right inlet: the stored list is the creation
atoms or the list one of those boxes sent last (`alist_list` / `alist_anything`), and a cell holds which, read with
one branch per list where the store's list is used. The left inlet takes the list method and `send NAME` as above (the
receives in Pd's bind order, newest-created first; a table's name is its `garray` list), and `get` with one or two
constant floats: each stored list's slice is known at compile time (`qsim.rs` `pd_list_store_get_range`, item 1's
rules), out of outlet 0 as a list, or a bang out of outlet 1 for a range outside that list. Every other method
(`append`, `prepend`, `insert`, `delete`, `set`: they make a list the finite set of constant lists does not hold), a
`get` of other atoms, a `send` to a name no receive or table is bound to and any other right-inlet message are
refused with `PD_LSTORE_QUEUE_REFUSAL` and the cause, which the `-Wunsent-receive` warning of the patch's host receive
repeats. When every store's left inlet takes only such constant boxes, each holding a `send` exactly `[send NAME(`,
or objects whose messages never carry the `send` selector, the names are known before the run
(`host.rs` `pd_list_store_sends_known_q`, over `msg::pd_list_store_sends_known`): those objects are a `trigger` with
no `anything` / `pointer` outlet, `bang`, `float`, `int`, `loadbang`, `metro`, `delay`, and a receive no object of
the patch sends to (its host messages carry only the selectors of the `route` boxes it feeds, and a host `send`
reaching the store has a run-time name, so that message's arm is refused and left out). The queue counts the names
as in-patch senders, and the no-sender proof rule (section 20) holds for the patch's other receives, so a plain
`[r pin]` is a host receiver (`host.rs` `connected_plain_recvs`; the receives of the store's names are no host
receivers), whether it feeds the store through a message box, a `[t b]` or straight. A store whose `send` name may
be chosen at run time (a `[t a]`, a receive an in-patch `s` sends to, any other object into its left inlet) keeps
every receive unproven.

hvcc mode keeps every refusal. Unit tests: `control/lstpd_tests.rs`, `control/lssend_tests.rs`,
`control/lsqueue_tests.rs` (a bang through a receive or a trigger, `get`), `listprep_cl0_tests.rs` (the split point)
and `lower/queue_delivery_tests.rs` `pd_list_store_send_runtime_list`; the suite's `tests/cases/lstpd.mk`,
`tests/cases/lssend.mk` and `tests/cases/lsqueue.mk`, `exact` + `trace` vs libpd in both pd modes.

## 104. An empty message box, libpd / pdlang mode

Pd's message box evaluates its binbuf for every message it takes (`src/g_text.c` at f009fd8d `message_bang`,
`message_float`, `message_symbol`, `message_list`, `message_anything`, ~407-430: `binbuf_eval(x->m_text.te_binbuf,
&x->m_messresponder.mr_pd, ac, av)`); an empty binbuf has no atoms, so `binbuf_eval` (`src/m_binbuf.c` ~588) sends
nothing and posts nothing (libpd: `[loadbang] -> [t b b]` into an empty box -> `[print X]` beside `[1( -> [print Y]`
prints only `Y: 1`; the same from a `metro`, its bang, `[f 3]`'s float, a list and `[foo 4(`). In libpd and pdlang
mode both routes do the same: the static schedule (`sim.rs`, the message box's send once the body is substituted:
an empty message returns with nothing sent; `Sim::pd_range_posts` has posted nothing, the body holding no `$N`) and
the run-time queue (`qsim.rs` `QSim::send_msg_box`: a box with no local message and no `;` part returns with nothing
sent), so the box's outlet makes no queue cell and no statement. A `set` into the box keeps its own method (the box
then holds the new atoms). hvcc mode keeps the refusal
"an empty message box is not supported" for a fed box (`refused`); an unfed one builds with hvcc's warning, as before
(`tests/cases/ctlvec.mk` `ctlvec-test-empty_message-hvcc`). Tests: `control/emsg_tests.rs` (a bang, a float and a list
on each route, hvcc mode) and `tests/cases/emsg.mk` (`emsg_a_*` at load, `emsg_b_*` / `emsg_c_*` / `emsg_d_*` from a
`metro`), `exact` + `trace` vs libpd in both pd modes.

## 105. A `set` into a message box on the run-time queue, libpd / pdlang mode

Pd's `message_set` (`src/g_text.c` at f009fd8d) is `binbuf_clear` then `binbuf_add(argc, argv)`: the box's atoms
become the `set`'s, any count, and nothing is output; a later bang, float, list or other message makes the box
`binbuf_eval` what it now holds (section 104: nothing for an empty box). The static loadbang schedule runs this as Pd
does (`sim.rs` `pd_msg_method`). The run-time queue has no run-time message shape: a box's every output is generated
at compile time, so it models a `set` only where the shapes the box can hold are known from the patch.

What is built (`qsim.rs` `QSim::pd_msg_cells`, `pd_msg_set`, `pd_msg_output`): a box whose text is one message of
constant atoms, floats and symbols, or none (no `$k`, `,` or `;`, wired to no `send`), into whose inlet a message box
with a part starting with `set` is wired. What it can hold is a set of shapes, each an atom pattern (`MsgAtom`): a
symbol (or `bang`) in place as a constant, a float as a place whose value is a run-time cell. The shapes are the box's
own (`[foo 1(` is `foo` then a float, its float 1) and each such setter part's (the atoms after `set`: a setter's `$k`
a float place, filled from the setter's own input when it sends; `[set foo $1(` is `foo` then a float). The box keeps
one value cell per place of the longest shape (each its own float there at creation, 0 elsewhere) and, when there is
more than one shape, a shape cell holding the current shape's code (its own at creation): a shape of floats alone is
coded by its count, so a box of floats alone keeps the cells and the branches it had when only counts were told
apart, any other shape by -1, -2, ... A `set` whose atoms fit a shape (the same symbols at the same places, floats at
its float places) stores its floats in the cells of their places and the shape's code in the shape cell; any other
message into the box outputs, per shape, that shape's atoms, each float loaded from its cell, as one message, which
the box's responder sends on as it does a box of those atoms (`QSim::pd_box_out_q`: a symbol first makes it that
selector's message, as from `[foo $1(`; `bang`, `symbol`, `list` and `float` first are cut as the responder cuts a literal
box's message, `pd_box_list` and `pd_responder_cut_q`; the empty shape sends nothing), in a `QStmt::If` chain on the shape cell with exactly one arm taken. A box
every setter gives its own shape has no shape cell and no branch: one cell per place alone. So an empty box set to `7`
or to `foo n` (`[set foo $1(`), a one-float box set by `[set $1 7(`, a bare `[set(` that empties a box, a box
`[foo 1(` set to `bar n 2` or `5` by two setters, and `[set foo(` then `[set 3(` into one box (two shapes of one count)
all follow Pd. A loadbang-only `set` of a symbol was already built on the static loadbang schedule (`sim.rs`
`pd_msg_method`), and still builds there.

What stays refused, and why: a `set` whose atoms fit no shape is `QUEUE_MSG_SET_SHAPE_REFUSAL`: a run-time symbol (a
setter's `$k` fed a symbol at run time, or a dollar symbol such as `[set foo$1(`, whose part gives no shape), or a
shape none of the wired setters gives (one that reaches the box through another object, such as `[t a]`, beside a
setter): the box would hold a symbol or a pattern no generated arm has. A box with a `$k` or a dollar symbol, a `,` or
`;` part, one wired to a `send` (the `;` desugar splits a box into parts a `set` would reach separately,
`pd_msg_split_part`), and a box only a `set` through another object reaches are `QUEUE_MSG_SET_BOX_REFUSAL`: their
output depends on the incoming message or on more than one box. A `set` made by another object (`[list prepend set]
-> [list trim]`, its shapes known at compile time) stays refused too: the shapes would have to be collected before the
box's cells are made, but the queue's generation (`build_queue::bq_passes`) makes them as it goes, in pass 0, which
is itself the program every analysis reads, and pass 1 must allocate exactly pass 0's cells: a box banged before the
`set` is generated would already have its cells. Collecting them needs a pass of its own before pass 0. The `add*`
methods are `QUEUE_MSG_EDIT_REFUSAL`. hvcc mode keeps hvcc's message box, which has no `set` method (the box outputs
its own atoms). Tests: `control/msgset_tests.rs`; the suite's rows p342 (`tests/cases/vanobj.mk`),
`tests/cases/mset.mk` (`mset_a_*` an empty box set to `7`, `mset_b_*` one float to two, `mset_c_*` a bare `set`
between two bangs, `mset_d_*` two setters of different counts through `[sel 0]`) and `tests/cases/msets.mk`
(`mss_a_*` `[set foo $1(` into an empty box, into `[print]` and `[route foo]`; `mss_b_*` `[foo 1(` set by
`[set bar $1 2(` and `[set 5(`; `mss_c_*` `[set foo(` and `[set 3(` into `[7(`), `exact` + `trace` vs libpd in both pd
modes.

## 106. A control float into a filter's coefficient inlet, libpd / pdlang mode, static loadbang schedule

Pd 0.56-5 (src at f009fd8d): `lop~`'s cutoff inlet 1 is a signal inlet with a scalar (`signalinlet_new(&x->x_obj, f)`,
src/d_filter.c:158), so a float there sets the scalar the DSP reads while no signal is connected; `hip~`'s cutoff 1 is a
float inlet calling `sighip_ft1` (d_filter.c:32), `bp~`'s 1 / 2 call `sigbp_ft1` / `sigbp_ft2` (d_filter.c:270-271) and
`vcf~`'s q 2 calls `sigvcf_ft1` (src/d_osc.c:312, 323: `f < 0 -> 0`, `f > BIGFLOAT -> BIGFLOAT`, then `c_q = f`). Each
value is read by the next DSP tick.

The front end gives each such inlet a `sig~` the control plan writes, so a float into it is a `CtlOp::SigSet` of the
static loadbang schedule (or of a `del` dispatch it folds) and a store of the run-time queue:

- `lop~` 1: `insert_binop_vars` puts a message-driven `sig~ <creation cutoff>` in front of an inlet fed only by control
  edges (`desugar::pd_lop_cutoff_scalar`); the lowering reads it as a signal cutoff (Pd's `siglop_perf_vector`, which
  forms the same coefficient each sample as `siglop_perf_scalar` forms each block, so the output is the same).
- `hip~` 1, `bp~` 1 / 2, `vcf~` 2: `desugar::pd_sigmeth_inlets` gives the filter its carrier (`SigMethRole::HipFc`,
  `BpFc`, `BpQ`, `VcfQ`: a `sig~` holding the creation value, feeding an inlet past Pd's) and re-points every control
  edge into the inlet into the carrier's inlet 0 (a `vcf~`'s hidden `[route ft1]` too). The kernels compute
  `sighip_ft1`'s / `sigbp_docoef`'s coefficients from the carrier's value; `vcf~`'s kernel clamps it as `sigvcf_ft1`
  does (eval.rs, the `PdVcf` arm). A `vcf~` whose q is so carried also lowers its `clear` (its `ClearGen` carrier).

**Scope rule.** The static loadbang schedule takes every loadbang-time float (a message box, a `t`, a `value` chain
whose inputs are loadbang-time constants, section 47) into those inlets, and the last one sent before the first DSP
tick is the one the filter starts with. A run-time source (a `metro`, a host-fed receive) reaches the same `sig~` and
keeps the run-time queue, which stores each float into it at its tick. A message box of one `symbol` message wired
into such an inlet is Pd's `inlet_wrong` post (next paragraph). What stays as it was: an inlet with another source
that may send a word (`[bang(`, a receive whose senders send one: Pd's `inlet_wrong` post, which a carrier would drop;
`src_sends` names the word) keeps its edges, and the static schedule's refusal stands (`fbat-f81_bp13`: "a message
edge into a signal-only object is not supported"); a `vcf~` whose creation q `sigvcf_ft1` would clamp (below 0 or above
`BIGFLOAT`; Pd uses it unclamped until the first q message) keeps the queue's q cells (section 35, Rule I) and the
static text `VCF_Q_STATIC_REFUSAL`; a `lop~` cutoff beside a signal on inlet 1 is ignored as before (`pd_lop_inlets`).
hvcc mode is unchanged. Tests: `control/desugar/filtstatic_tests.rs`, `control/desugar/sigscalar_tests.rs`; the
suite's `tests/cases/filtstatic.mk` (`fst_a`..`fst_d` one float into each inlet, `fst_e` / `fst_f` through a `value`,
`fst_g` `bp~`'s q, `fst_h` two floats into each, the later one kept, `fst_i` a `vcf~` q beside a `clear`, all on the
static schedule; `fst_r_*` a `metro` counter into each inlet kind, on the queue), `exact` + `trace` vs libpd in both pd
modes.

**A loadbang-time symbol on its way to a signal object (the pd modes).** Two shapes build on the static schedule, as
Pd runs them:
- A `pack` with a symbol slot (`s` / `symbol`) whose output reaches a signal object is lifted (`is_signal_lifted_value`):
  the simulation runs Pd's `pack` (`Sim::pd_pack`: a symbol slot starts as `symbol`, a message of the wrong type for its
  slot is Pd's `pack_symbol: wrong type` / `inlet: expected ...` post), and what it sends goes on by the other lifted
  classes' rules. `[symbol freq( -> [pack s f]` with `440` into its right inlet sends the list `freq 440`, which `[route
  freq]` does not match (`route_list` compares a symbol case with the selector, `list`; src/x_connective.c at f009fd8d),
  so the `osc~` behind it keeps 0 Hz; through `[unpack s f]` the float reaches the `osc~` and the symbol a `print`; an
  abstraction's `[f $1]` and `[symbol $2]` into `[pack f s] -> [unpack f s]` set the float.
- A symbol, or a selector the inlet has no method for, arriving at a signal object is dropped with Pd's console error,
  posted as an `error:` print at that point of the schedule. A message box wired straight into the inlet is re-pointed
  into a hidden post (`desugar::pd_filter_inlet_wrong`, `pd_sig_inlet_wrong_post`); a `symbol` message an `unpack` symbol
  slot sends into an `osc~` / `phasor~` posts from the simulation (`Sim::send_pd_entry`). The text per inlet kind: a float
  inlet (a `[*~ 0.1]`'s right inlet, `floatinlet_new`, src/d_arithmetic.c:128; `osc~` / `phasor~`'s phase inlet, `inlet_new(..,
  &s_float, gensym("ft1"))`, src/d_osc.c:80 and 246; `vcf~`'s q, `hip~`'s cutoff, `bp~`'s inlets) posts `inlet: expected
  'float' but got '<sel>'`, a secondary signal inlet (an argument-less binop's right inlet, src/d_arithmetic.c:137; `lop~`'s
  cutoff) `inlet: expected 'signal' but got '<sel>'` (`inlet_wrong`, src/m_obj.c:84-88, from `inlet_symbol` /
  `inlet_anything`, :143-205, or `floatinlet_class`'s anything method, :1006-1009), and the main inlet of `osc~`,
  `phasor~`, `cos~` or a `+~` / `-~` / `*~` / `/~` / `max~` / `min~` `<class>: no method for '<sel>'` (`pd_defaultanything`,
  src/m_class.c:298-301; a symbol reaches it through `pd_defaultsymbol`, these classes having no list method), as does a
  filter's main inlet for a `symbol` message.

Still refused: a symbol or a list that a lifted value object computes into any other signal inlet (the `sig~` the pd
modes put in front of a message-fed inlet: `route`'s reject outlet sending `-gain 0.5` into `[*~ 1]`, "a list from
`route` into a signal object"), a selector that is a method of the class (`[ft1 0.25(` into a lone `osc~`, above), a
`bang` or a list into a signal inlet (but a list into the main inlet of a class section 27 item 9 spreads it over), and a
symbol into a signal class other than those named here. hvcc mode is unchanged. Rows: `tests/cases/symsig.mk` (`ssg_*`, `exact` + `trace` vs libpd in both pd modes, the error lines
included); unit tests `simpack_tests.rs`, `symroute_tests.rs`, `desugar/filtstatic_tests.rs`.

## 107. Static-schedule refusals on the run-time queue, libpd / pdlang mode (built)

`ControlPlan::build` (`control/plan.rs`) tries the run-time queue after a static-schedule refusal only on named routes:
hvcc's table readers, the run-time timing of a coupled patch (`STATIC_RUNTIME_TIMED_REFUSAL`), `c63_queue_entry`,
`c64_queue_entry` (`env~`), and a timed patch whose timed path ends in `TIMED_QUEUE_REFUSAL`. Every other refusal is
returned, so a load-time chain the static schedule does not model ends in `value computation is not modelled by the
static loadbang schedule` or `runtime / host input is outside the static loadbang schedule` although `dev queue-diag`
says `queue: OK`. This section is the measurement and the design of a fallback: such a refusal is lowered on the
queue, with a warning, wherever the queue computes what Pd computes, and stays refused where it does not.

**The experiment.** A build of this tree whose `ControlPlan::build` hands a pd-mode refusal back to the queue as its
last step, after every route above: when the refusal (in the pd modes' words) holds one of the driver's
`[static-schedule]` texts (`driver/codes.rs`), the class check (`check_lowered_classes_opts`) runs and then
`build_queue`, whose plan is taken (`queue_plan_with_signal_cells`); on a queue refusal the refusal is returned with
the queue's reason appended. hvcc mode is not touched. A second switch handed every pd-mode refusal to the queue, to
find refusals of other codes the queue takes.

**Census.** Every `.pd` file of three collections compiled as a main patch (pdlang mode, `-c`, a native object, 30 s
per compile): Pd 0.56-5's `doc/2.control.examples` (28 files), PdParty's repository as of 2025-04-25 (1067) and
rjlib's as of 2016-11-29 (1786): 2881 files. Martin Brinkmann's collection was not available here.

| | files |
|---|---|
| build without the fallback | 257 |
| refused, `[static-schedule]` | 708 |
| of those, build with the fallback (by the refused box) | 251 (`tgl` 75, `floatatom` 63, `list` 58, `pack` 17, `route` 9, `timer` 8, `hsl` 5, `float` 3, `random` 3, `vsl` 2, `f` 2, `sel` 2, `until` 1, `hradio` 1, `unpack` 1, `receive` 1) |
| still refused: a top-level `inlet` / `outlet`, i.e. an abstraction compiled as a main patch | 360 |
| still refused: a class the class check does not lower (`textfile` 23, `cputime` 8, `element` 7, `soundfiler` 5, `fiddle~` 2, rjdj's sensor classes 10, ...) | 66 |
| still refused: the queue's or the lowering's own refusal (a symbol stored by a value object 13, a `set` into a message box 8, an `r~` with an input 5, a run-time `list append` right inlet 2, a numeric send name, a `$1-NAME` destination, one other) | 31 |
| refused with another code | 1873 |
| no verdict: the compile ran past 30 s with and without the fallback | 43 |

Handing every pd-mode refusal to the queue builds no file of another code. The one family of another code the queue
takes, a value GUI into a `*~` with no argument (PdParty's `hslider-range` test, `[message-into-signal]`, `queue:
OK`), is refused by the lowering after the plan was built (`dev route` says `route: none`), out of reach of a fallback
in `ControlPlan::build`. So the fallback's trigger is the plan's refusal, and within it the refusal's constant, not
its words: the texts below carry the same words.

**Rescued shapes against libpd.** Each shape is a loadbang chain whose value sets the gain of an `osc~ 220` and is
printed, with one box the static schedule refuses: an unfed `tgl` (user input only: it never sends in a headless Pd)
wired into the value box, or a loadbang bang into a `tgl`. Each is valid in Pd (no error post in `pd.trace.txt`
unless named), built under the public driver's receive rule (the `.default-receive` marker), rendered by
`tests/tools/plibpd.py` in libpd and pdlang mode, the same result in both:

| shapes | audio | trace |
|---|---|---|
| the value box `tgl`, `floatatom`, `hsl`, `vsl`, `nbx`, `hradio`, `f`, `int`, `unpack`, `pack`, `list append`, `route`, `sel`, `moses`, `clip`, `spigot`, `change`, `swap`, `mtof` (19), and a `tgl` value box with an unfed `hsl` as its second source | exact (inf dB) | line-exact |
| two root loadbangs into one `f`; a sub-patch's loadbang and the root's; an init `tgl` created before and after a loadbang, into one `f`; an init `hsl` and an init `nbx` into one sum; a 3000- and a 200000-step load-time `until` count; a 600-call synchronous chain; a send / receive at load; a float into a `tgl` (10) | exact | line-exact |
| control only (no signal): two `random`s drawn at load, a `seed` then two draws, a load-time `timer` reading, a `random` and a `receive` beside an unfed `tgl`'s `metro` (5) | silent on both sides | line-exact |

So Pd's load order (loadbangs across canvases, the IEM GUIs' init outputs among them), `random`'s seeds and the queue's
loop and depth limits gave no difference on these shapes. The queue's capped delay pool binds as it does on every
queue plan: 300 messages of one load-time message box into a `pipe` deliver 256 and post the drop (the
`delay-pool-cap` warning; that shape is on the queue already, not a rescue).

**Where the queue differs from Pd.** The unit tests that pin a refusal as "stays refused" give the other family: a
message whose handling Pd defines in a way the queue does not copy. Rendered as above (`loadbang -> [msg( -> [CLASS]
-> sig~ -> dac~`, the unit tests' `chain` shape, and its right-inlet form):

| shape | the queue against Pd |
|---|---|
| `[select 3]` given `3 4` | the queue bangs outlet 0; Pd spreads the list (4 sets the case first), so 3 is rejected |
| `[moses 3]` given `1 2` | the queue sends `1 2`; Pd sets the threshold to 2 and sends 1 |
| `[spigot]` given `1 2` in its right inlet, then 3 | the queue opens it and sends 3 (a DC 3 out of the `sig~`), with no post; Pd posts `inlet: expected 'float' but got 'list'`, stays closed and is silent |
| `[route 3]` given `7 8` in its right inlet, then 3 | both post the inlet error and bang outlet 0; the bang into `sig~` is Pd's `sig~: no method for 'bang'` post, missing from the queue's trace (built, the warning naming the post) |
| an empty list into `sig~` (`[list split 1]`'s outlet 1, `[list append]` given `bang`) | the audio is the same; Pd's `sig~: no method for 'bang'` post is missing (built, the warning naming the post) |
| a symbol into `sig~` (`[unpack s 0]` given `list foo 3`, `[spigot 1]` given `symbol x`, `[route 3]` given `3 x`) | the audio is the same; Pd's `sig~: no method for '<symbol>'` post is missing (built, the warning naming the post) |

Other shapes of this family match Pd (`[list append 7]` or `[list append]` given `3 5` into `sig~`, a type mismatch
into `unpack f f`, a list into `spigot 1`, `[symbol x(` into `route 3`, a loadbang `[ft1 0.25(` into a lone `osc~
440`), but they are told apart from the others by nothing the plan holds. What every one of them shares, and no
rescued shape of the tables above has, is the verdict of the build modelling the lifted classes
(`ControlPlan::take_lift_verdict`, `dev route`'s `lift:` line): it refuses with a cause of its own, about the message
(`a bang, a list or a symbol into `select``, `a list from `list` into a signal object`, `an empty list ...`, `a message
into `unpack` with an atom of another type`, `symbol atom `x`: symbols other than `stop` ...`), where a rescued patch's
lift build refuses with a class's reason or does not run. Each of those texts ends in `is not modelled by the static
loadbang schedule` too, which is why the words cannot be the trigger. Of the census's 251 files every one passes this
rule.

**The design.**
- Falls back (libpd and pdlang mode): a refusal of the static schedule's class check, exactly one of `msg.rs`'s
  `refused_reason` texts after the `control: `X` (node N): ` prefix (`runtime / host input is outside the static
  loadbang schedule`, `value computation is not modelled by the static loadbang schedule`, `a periodic / runtime-timed
  control object is outside the static loadbang schedule`, `a GUI atom is runtime / host input`, `tables are outside
  the static loadbang schedule`, `control that reads a signal is outside the static loadbang schedule`, `control output
  is outside the static loadbang schedule`, `not part of the static loadbang schedule`), when the lift build did not
  run or refused with one of the same texts; checked as the last step of `ControlPlan::build`, after every route
  above, so no patch any route takes now changes its route. The texts become named constants the fallback and
  `driver/codes.rs` both read. The class check runs before `build_queue`, as at `c63_queue_entry`; the plan is
  `queue_plan_with_signal_cells`'s.
- Stays refused: hvcc mode (unchanged); a refusal of another text; a patch whose lift build refused with a cause of
  its own (the table above: the queue differs from Pd on a list into `select` / `moses` and into `spigot`'s right
  inlet), but for the messages below; a queue refusal, with the queue's reason appended after the static text as the
  other routes append it (`; the run-time control queue refuses it: ...`); a patch whose lowering refuses it after
  the plan (`[message-into-signal]` above).
- Falls back, naming Pd's post: a message `sig~` has no method for wired into a `sig~` (a bang or an empty list, `no
  method for 'bang'`; a symbol, `'symbol'`; a message of another selector, that selector). Pd posts `sig~: no method
  for '...'` for each, the queue drops it without the post, and the audio and every other trace line are the same
  (the six shapes of the table above and `[1( -> [until] -> [sig~]`, measured against libpd in both pd modes; the
  queue makes the `inlet: expected 'float' but got 'list'` post of `[route 3]`'s right inlet as Pd does). A
  connection counts when every message it carries is one of them, read from the patch's shape (`pd_sig_posts`,
  `control/plan.rs`), never from the lift build's text: an outlet that only ever sends a bang (`until`, `bng`,
  `loadbang`, `metro`, `delay`, a `trigger` `b` outlet, a `select` match outlet), or the constant messages of message
  boxes followed through `list split`, `list append`, `unpack`, an open `spigot` and a float `route` (nothing into a
  right inlet, but lists of two atoms or more into a one-case `route`'s, which Pd's float inlet refuses, keeping the
  case). A lift build refusal of its own cause falls back only at a box those messages were followed through (the
  sending box, or a message box wired into it): a `select` match outlet's bang does not account for the list into
  that `select`, whose reject outlet Pd and the queue send differently.
- The warning: `queue-fallback`, at the refused box, in the docs/CLI.md "Warnings" form: `<file>:<line>:<col>:
  warning: `tgl` (object 2): built on the run-time control queue: runtime / host input is outside the static loadbang
  schedule [-Wqueue-fallback]`, once per compile (the first refusal's box; the queue may run other boxes the static
  schedule did not reach); for a message `sig~` has no method for, the text goes on `; Pd posts `sig~: no method for
  'bang'` here; the queue drops the message` (each post the patch's messages make, joined by `and`). It obeys `-W`:
  `-Wno-queue-fallback` silences it, `-Werror=queue-fallback` makes it the error the patch gave without the fallback,
  so a build can still insist on folded control.

**Cost.** Per rescued shape against its folded counterpart (the same shape without the unfed `tgl`, or with the
`tgl`'s load-time value as a message box, which the static schedule folds into a constant gain): thumbv7em `-Os`
`.text` (`arm-none-eabi-size -A`, every `.text*` section) and native CPU ns per sample (the benchmark's C timing
driver, kept outside this repository, timed with the thread's CPU clock: 752 ticks, the minimum of 30 renders, three
runs; the host's load average was 27-39 on 16 CPUs):

| plan | shapes | `.text` bytes | ns/sample, best run | ns/sample, worst run |
|---|---|---|---|---|
| folded (static schedule) | 20 | 374 each | 0.79-0.82 | 0.81-0.82 |
| rescued (run-time queue) | 26 | 1194-1622 | 0.81-1.03 | 1.02-1.17 |

A rescued plan adds 820-1250 bytes of `.text` (3.2-4.3 x the folded patch; the dispatch, the queue's cells and the
plan's handlers, more for a longer chain: 1622 for the 600-call chain) and, per sample, from nothing measurable to
about a quarter more CPU: 45 of the 78 queue runs took 1.0-1.17 ns/sample, no folded run more than 0.823. The growth is
largest where folding leaves only a constant, the shapes here, whose signal part is two boxes; a patch with more
signal work pays the same absolute per-tick cost.

**Files of the change that builds it.** `crates/pdlang-control/src/control/plan.rs` (the fallback and its rule),
`crates/pdlang-control/src/control/warn.rs` (`QUEUE_FALLBACK`), `crates/pdlang-control/src/control/msg.rs` (the
`refused_reason` texts as constants), `crates/pdlang-driver/src/driver/codes.rs` (its `static-schedule` rule reads
them), docs/CLI.md (the warning's row; the routes list under "Exit codes"), docs/DIAGNOSTICS.md, and a row family of
the rescued shapes in `tests/` (`exact` + `trace` vs libpd in both pd modes). The pins that move: with the experiment's
trigger 28 unit tests fail, in `simflow_tests.rs`, `simlist_tests.rs`, `simpack_tests.rs`, `simscalar_tests.rs`,
`simvalue_tests.rs`, `simsym_tests.rs`, `symroute_tests.rs`, `routetype_tests.rs`, `absarg_tests.rs`,
`pduntil_static_tests.rs`, `desugar/linestatic_tests.rs`, `lower/unit/loadfix_tests.rs`, `driver/devroute_tests.rs`
and `driver/diag/queue_cause_tests.rs`; most pin the message-level refusals the rule keeps, the rest
(`loadfix_tests.rs`, `devroute_tests.rs`, `queue_cause_tests.rs`, `pduntil_static_tests.rs`) are read against the
rule. `git grep` of the texts lists the docs and `tests/cases/*.mk` rows that name them (`atomtype.mk`, `fbat.mk`,
`jtop.mk`, `vanilla.mk`, `msgtype.mk`), `crates/pdlang-front/data/vanilla-0.56-5.tsv` and `tests/deviations.tsv`.

**As built.** `ControlPlan::queue_fallback` is the rule above with the `sig~` posts' shape test; the texts are
`msg.rs`'s `STATIC_*` constants (`STATIC_CLASS_REFUSALS`, re-exported from `control::warn`), seven of which the
driver's `static-schedule` code names (`STATIC_NOT_PART`, a placeholder box's, keeps the fallback code). Under the
rule 11 unit-test pins move to "builds with the warning" (the `list store` / `pack` / `clip` / `f` / `sel` chains of
the `sim*_tests.rs` "moves no text" tests, a pointer slot into `sig~`, and the number box of `loadfix_tests.rs`);
the other pins of the experiment's 28 hold. `tests/cases/qfallback.mk` holds 16 rescued shapes, `exact` + `trace`
against libpd in both pd modes, the seven `sig~` post shapes (`qfb_s` .. `qfb_y`), `exact` + `trace-except` the post
+ `warned` with the post's text, and two that stay refused (the list into `select`, `-Werror=queue-fallback`); the
`corpusreg.mk` rows `pcrg_a`, `_b`, `_d` and `_e` build `exact` + `trace` too.

**A timed box after another refused box.** The static and timed paths' class checks stop at the first box of a class
they do not model: a loadbang `metro` counter whose `f` is saved before its `metro` is refused for the `f`, the
counter saved the other way for its `metro`, which the timed path hands to the queue. So the timed path reads the
patch for a box it hands to the queue (`metro`, a control `line`) when its first refusal is another box's
class-level text, and both orders take the queue, with no warning, in every mode, rather than this fallback (with
its warning) or, in hvcc mode, the refusal (`pcrg_e_metrofirst` / `_metrolast`, built with
`-Werror=queue-fallback`; hvcc mode against hvcc: inf dB on both, `ci/probe.sh`). A queue refusal there gives the
refusal the patch gave before.

## 108. A `loadbang` sent to a canvas name, libpd / pdlang mode (built)

A `loadbang` sent to `pd-<name>` (a `;` part, or a message box into `[s pd-<name>]`) runs Pd's `canvas_loadbang` on
each `[pd <name>]` bound to it, the one restored last first (src/g_canvas.c :1113-1180, src/m_pd.c `pd_bind` at
f009fd8d): `desugar::canvasmeth` adds a hidden `[r pd-<name>] -> [route loadbang] -> [t b ...]` wired as the
canvases' `[loadbang]` boxes are, in Pd's walk (abstraction instances, then sub-patches, then the canvas's own boxes),
so the message is an ordinary send on the static schedule and on the run-time queue alike; its refusals (another
class's `loadbang` method, a `clone`, a receive of the name, a recursion, a name it does not know) are in the module
doc. The loader keeps a `#X restore`'s `pd <name>` as the placeholder's body so the pass can tell which canvas a
name binds. `tests/cases/canvaslb.mk` holds the rows.
