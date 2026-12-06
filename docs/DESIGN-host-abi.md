# Host ABI 2: one atom call each way, addressed by descriptor index

The design of `PDLANG_CTX_ABI 2`: one general host message call into the patch (`pdlang_send`) and one out of it
(`pdlang_host_send`), both over `pdlang_atom`, with receivers and sends addressed by their index in
`pdlang_param_info`'s table instead of by hvcc's name hash. It replaces ABI 1's float-only, hash-addressed
`pdlang_send_message` (docs/STATE-ABI.md "Host message input") and the float-only, hash-addressed
`pdlang_host_send` (STATE-ABI.md "Host output: the `pdlang_host_send` import"). Section 9 is the build plan and says
which steps are built (H0, H1, H2a and H2b1: `pdlang_send` beside `pdlang_send_message`; H2b2-out: `pdlang_host_send`
by index and `PDLANG_CTX_ABI 2`; H2b2-rm: `pdlang_send_message` removed from the ABI, section 1's wrapper in its place;
H3a part (1): the pd modes' bang into every receiver and the kind mask; H3a parts (2)-(3) and H3b; H4 parts (a)-(c):
`--max-host-pending`, `--host-send` and the `SENT_HOST_*` change). The size and cost numbers are static (no hardware, D16) and come from docs/OWL-PROFILING.md section 26,
which measured today's per-count dispatch against a prototype of the one-path dispatch on the 54 gated OWL library
patches.

## 1. What changes for a host

```c
#define PDLANG_CTX_ABI 2

/* Host input: a message to the receiver at descriptor index `receiver` (an entry of type 0, 2 or 4), delivered
 * `delay_ms` after the start of the next pdlang_process call's first sample, as ABI 1's pdlang_send_message.
 * atoms[0] of type 2 (a symbol) is the message's selector; otherwise the message is a bang (n == 0), a float
 * (n == 1) or a list (n >= 2). Returns 1 queued, 0 refused (section 5). */
int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);

/* Host output, defined by the host: a message leaving the send at descriptor index `send` (an entry of type 1, 3
 * or 5), at the dispatch's timestamp, before the in-patch receivers of the same name. atoms[0] of type 2 is the
 * selector, as above. The array is valid during the call only. */
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *atoms, int32_t n);

/* Source compatibility for a float-only host: no ABI symbol, a wrapper over pdlang_send. */
static inline int32_t pdlang_send_message(void *ctx, int32_t receiver, double delay_ms,
                                          const float *f, int32_t n) {
  pdlang_atom a[PDLANG_SEND_MESSAGE_MAX];   /* 16 */
  if (n < 0 || n > PDLANG_SEND_MESSAGE_MAX) return 0;
  for (int32_t i = 0; i < n; i++) { a[i].type = 1; a[i].f = f[i]; a[i].s = 0; }
  return pdlang_send(ctx, receiver, delay_ms, a, n);
}
```

`pdlang_atom` is unchanged (`include/pdlang.h`: `{ uint32_t type; /* 0 bang, 1 float, 2 symbol */ float f; const char
*s; }`), so `pdlang_host_print`'s atoms and these are one type. A bang atom inside a message is Pd's `A_NULL`-free
encoding of nothing: it is accepted only as `n == 0` (a host that passes a type-0 atom at index `i` of a longer
message gets 0). The wrapper keeps a float host compiling; it takes the INDEX, not the hash, so such a host changes the
one line that computed a hash (`harness/pdlang_param_shim.c`, `PdlangPatch.cpp`, `tests/host.c` already look the name
up in `pdlang_param_info`). `pdlang_send_message` and the old `pdlang_host_send` are removed from the ABI (a clean
break, as `pdlang_process` was): an ABI-1 host fails at the link or at the `PDLANG_CTX_ABI` check, never at run time.

## 2. What a receive gets: Pd's message kinds through one path per receiver

**pd modes (libpd, pdlang).** `pdlang_send` is libpd's host input for the receiver's name: atoms[0] a symbol S is
`libpd_message(name, S, n - 1, atoms + 1)`; otherwise n == 0 is `libpd_bang`, n == 1 `libpd_float`, n >= 2
`libpd_list`. At the receive this is Pd's `receive_bang` / `receive_float` / `receive_symbol` / `receive_list` /
`receive_anything` (`src/x_connective.c:318-347` at f009fd8d): the message leaves `[r NAME]`'s outlet as it came. A
symbol message is the selector `symbol` with one symbol argument (`{ sym "symbol", sym "foo" }`); a lone selector
symbol (`{ sym "set" }`) is the message `set` with no arguments. What each box below does with it is that class's own
method, which the queue already models per class for the in-patch messages (`control/qsim.rs` `send_plain`; e.g.
`obj_list`'s distribution, `src/m_obj.c:296`, for a binop, `pd_defaultlist`, `src/m_class.c:374`, for a box with no list
method).

**One dispatch path per receiver.** Before H1, `bq_host_targets` (`control/build_queue.rs`) compiled one target per
receiver and float count 1..4 (and a bang for an `@hv_event`), each with its whole body. ABI 2 compiles ONE target per
receiver (H1 built it with one arm per count, section 9).
Its body reads the message header from the node (below) and branches, at the first hop, to the methods the receiver's
boxes have: bang, float, list (the class's list method with a run-time length: it reads atoms 1..n-1 into the box's
own inlets only, then the float method), symbol, and each selector the patch knows that a first-hop class takes
(`set`, `stop`, ...). Everything downstream of a first-hop method is the existing simulation; where two methods reach
the same continuation the queue's shared-body pass already outlines it (`QMemo` procs called from two or more sites,
`OUTLINE_MIN_STMTS`), so a float and a list into `[* 2]` share their continuation instead of being compiled twice.

The prototype (OWL-PROFILING section 26, `hostabi-proto.patch`) built the bang and float half of this: one target per
receiver whose float path is today's 1-float body and whose bang path is a bang into the receive. It also tried a
naive list path (atoms 1..3 sent into inlets 1..3 of every first-hop box) and showed why the list method must be the
class's: a box without those inlets takes the send as one of its own methods, and FlynnsFrontier's `.text` grew 3.1 KB.
A first-hop box's cold inlet that is folded today (the right inlet of `[* 2]` with nothing connected to it) has no
cell, so a guarded store into it compiles to nothing: in the pd modes Pd's `obj_list` keeps the list's second atom in
that inlet for the next float, so such an inlet becomes a state cell as soon as a host list can reach it. (In the
probe of section 26, hvcc mode's 2-float target multiplies the two floats and stores nothing; which of the two hvcc
does is for the step that builds lists to check against hvcc.)

**What is built (H3a, section 9): one build-wide flag, `--host-atoms=float|all`.** The kinds below past floats are
built at `--host-atoms=all`, the default, because a Pd receive accepts any message and pd-editor and libpd hosts
expect that; at `--host-atoms=float` none of them is, and every host receiver takes 1..4 floats only, plus a bang as
an `@hv_event` receiver (and a plain receive no one sends to, and the MIDI input names) as before H3a: the build for a
host that sends floats only (OWL). The setting is the build's, not a receiver's (no attribute): it is a thread-local
the build carries onto the control-plan thread (`control/host.rs` `with_host_atoms`), and `build_queue_with` builds
the arms only at `all` (`BqCtx::host_kinds`). hvcc mode's `all` is below ("hvcc mode", H3b); at `float` hvcc mode's
IR is what it was before H3b. At `all`, in libpd and pdlang mode:
- A bang into every host receiver, as `[r NAME]` passes one on (`receive_bang`): its target gets a bang arm after the
  float arms, sent into every receive of the name as an in-patch bang is. A receiver that had one already (an
  `@hv_event`, a plain receive no one sends to) keeps it; for the others (an `@hv_param` / `@owl` receive, a MIDI input
  name, a `--host-receive` name) the arm is optional.
- `symbol S` (atoms `s:symbol s:S`): one arm sending `symbol` with a run-time symbol id (`QAtom::Id`) into the
  receives, only for a receiver whose first-hop boxes all lower a run-time symbol (`QSim::takes_sym_id`); a box that
  cannot (`QUEUE_SYMID_REFUSAL`) leaves the arm out.
- Selectors. A receiver gets a selector arm for each symbol case of a `route` its receives feed (`route_anything`
  matches a message's selector), once each in the boxes' order, the names Pd dispatches as message kinds (`bang`,
  `float`, `symbol`, `list`, `pointer`) excluded; each such selector alone and followed by 1..3 floats is one arm, and
  every first-hop box takes it by its own class method (`[print]`'s anything included). A selector no `route` names has
  no arm, even where a first-hop class takes any selector.
- A symbol after the first atom (H3b): a list led by a float with a symbol among atoms 1..3 (`1 x 2`, `3 bar`), and a
  selector's arguments holding a symbol (`foo 1 bar`, `foo x`), each kind sequence one arm, for a receiver whose
  first-hop boxes all lower a run-time symbol (as `symbol S`). The symbol is looked up as atom 0's is (the plan's
  static table, else 0 until S6) and its id travels in its own payload word (section 3). Row `phab_h3late`.

Each such arm is generated on the queue's simulation, which is restored from a copy when the arm does not compile, so
a receiver whose first-hop boxes cannot take a kind does not take it and `pdlang_send` answers 0 for it (section 5);
were the whole plan then to fail on a budget the arms spent, it is built again without any of them
(`control/build_queue.rs` `bq_host_targets`, `build_queue_with`). No patch that compiles at `float` is refused at
`all`. Rows: `phab_h3bang`, `phab_h3sym`, `phab_h3route`, `phab_h3notab` (at `all`) and `phab_h3float` (the suite's
`HOST_ATOMS` argument, `float`), each exact and trace against libpd in both pd modes (`tests/cases/hostabi.mk`).

**hvcc mode.** hvcc's host calls build an `HvMessage` of typed elements and queue it for the receiver's hash:
`hv_sendSymbolToReceiver` is one `HV_MSG_SYMBOL` element (`HeavyContext.cpp:82-88`), `hv_sendMessageToReceiverV`
takes a format string, `'b'` bang, `'f'` float, `'s'` symbol, `'h'` hash, one element each (`HvHeavy.cpp:184-208`), and
`sendMessageToReceiver` stamps `blockStartTimestamp + max(0, delayMs) * sr / 1000` and returns false only when the
input queue is full (`HeavyContext.cpp:114-137`; all in `hvcc/generators/ir2c/static/` of hvcc 6fa166d). hvcc has no
selector: a message is its element list, and a box tests an element by type or compares a symbol by string or hash
(`msg_compareSymbol`, `HvMessage.c:113-119`; the types `HvMessage.h:27-30`). So in hvcc mode `pdlang_send` maps atom
`i` to element `i` (type 0 bang, 1 float, 2 symbol), atoms[0] included, and the receive passes the message on as hvcc's
`cReceive` does; a bang element inside a longer message is hvcc's `'b'` and is accepted there (the pd modes' rule above
is Pd's). The new call matches hvcc's API more closely than today's: hvcc's `hv_sendFloatToReceiver`,
`hv_sendBangToReceiver`, `hv_sendSymbolToReceiver` and `hv_sendMessageToReceiverV` with a format of `b` / `f` / `s`
letters are each one `pdlang_send` call. hvcc's `'h'` (a raw hash element) has no `pdlang_atom` type and stays
unsupported.

**What is built in hvcc mode (H3b).** At `--host-atoms=float` nothing changes: 1..4 floats, and a bang only into an
`@hv_event` receiver. At `all`, the default:
- a bang into every host receiver (`hv_sendBangToReceiver`), where its arm compiles; a message of one bang element is
  the bang;
- for a receiver whose first-hop boxes are all `[print]`s, one arm per typed element list of 1..4 elements that is
  not floats only or the bang (each element a bang, a float or a symbol: `1 bang 2`, `bang x`, `late`, `foo 3`), the
  message passed on element by element as `cReceive` does. Into any other box such an arm compiles the box's
  continuation once more per element list (OWL-PROFILING section 26 "H3b"), so a receiver feeding a `route`, a message
  box, a `trigger`, ... takes floats and the bang only;
- a symbol element is a run-time symbol id, compared by id where a box compares it (one id per string, so as hvcc's
  `msg_compareSymbol` compares the string): hvcc mode's `route` of symbol cases compares a symbol element with each
  case's id (`qsim.rs` `switchcase`, `switch_at`), built but reached by no host arm until a receiver feeding a
  `route` gets typed arms. hvcc mode's symbol table is every symbol of the patch's message boxes (and any interned by
  the arms), so a host symbol the patch's message boxes do not name answers 0 until S6, as in the pd modes.
Rows: `phab_hvbang-hvcc` and `phab_print-hvcc` (exact and trace vs hvcc, with their `-wasm32` / `-thumbv7em` rows;
each patch names its symbols in an unconnected message box).

## 3. The message buffer: node layout, atom types, the caps

A host message is a node of the run-time queue, as today (STATE-ABI.md "Host message input", "Layout"). Its payload
words are:

| word | contents |
|---|---|
| 0 .. N-1 | atom `i` in word `i`: a float's bits, or a symbol's id as the f32 VALUE `k` (DESIGN-symbols.md section 1) |
| N | the header: `n` in bits 0-7; atom `i`'s kind in bits `8 + 2i`, `9 + 2i` (0 bang, 1 float, 2 symbol) |

with `N` = `--max-host-atoms=N` (default 4, today's float count; 1..12, so the header's 24 kind bits hold every atom).
Built: floats and the bang (`QTarget::host_header(n)`; a bang is 0), in every mode; a target lists the headers its
arms test (`QTarget::host_hdrs`). The symbol messages of `--host-atoms=all` (section 2; built in the pd modes) use
the same kind bits with `n <= 4`, so bits 16-31 are free: there a message whose atom 0 is a symbol carries that
symbol's id in bits 16-31 (`QTarget::host_sym_header`), and one compare of the header selects a selector's arm (ids
below 2^14, `HOST_SEL_ID_MAX`, so the word's bits read as an f32 are finite). Only a plan with such an arm passes the
header from `pdlang_send` to `pdlang_q_push` (a 7th argument); every other plan, every plan at `--host-atoms=float`
included, computes the all-float header from `n` in `pdlang_q_push`.
A symbol after the first atom (H3b) sets its kind bits (2) and carries its id in its own payload word, the f32 value
`k` (word `i` for atom `i`), as `symbol S`'s atom 1 always has: bits 16-31 keep atom 0's id only, so one compare of
the header still selects the arm, and the arm reads the later ids from their words. hvcc mode's typed elements use
the same kind bits (a bang element is kind 0, its word 0) with no id in bits 16-31 (hvcc has no selector), and a
message of one bang element is given the bang's header, 0.
`--max-host-atoms` past 4 (H4 part (d), built) needs those bits back: the id then stays in word 0 (its f32 value, as
a later symbol's) and the arm compares it there. The symbol-led arms of one header (its kinds only) are then one arm
of that header, an `If` chain on word 0 (`QTarget::host_sels` pairs each such arm's header with atom 0's id,
`QTarget::host_arm_sel` finds it), and `pdlang_send.sel` holds (target, header, id) triples, the id matched against
word 0 (the f32 bits; an all-ones id for an entry whose atom 0 is no symbol). At N <= 4 every object is the one a
build before the flag writes: the header carries the id, the table pairs. N sets the float lists (1..N) and a
selector's floats (0..N-1); a message with a symbol after its first atom and hvcc mode's typed element lists stay at
most min(N, 4) atoms (their arms grow as 2^n and 3^n with the length).
The header follows the atoms (H1, built): a host target's `npay` words are the ones the range analyses give the
receiver's declared `@hv_param` range (`control/rule_t.rs` `host_pay`), so with the header last those are the atoms only
and the header is unknown there; in word 0 it would take the atom range, and a header test such as "the bits are a
1-float header" would be decided false for a range that excludes that tiny denormal, pruning the arm from the bounds.
The payload width of every node is the plan's widest target (`QueuePlan::max_pay`, `queue_init.rs` `QLayout::of`), so
a host plan's nodes grow from `P >= 4` to `P >= 1 + N` words. Measured on the prototype (one count word, N = 4): the
ctx grows by one word per node, a median 1048 B (hvcc mode) and 1040 B (pdlang mode) on the 54 patches, 5296 B on the
plan with the most nodes (TralfamadorianDelay). The header replaces the prototype's float count word, so the default's
cost is that measured word. A plan could instead keep host atoms in a separate buffer of `HOST_NODES x (1 + N)` words
with the node holding its slot; that saves the extra word on the non-host nodes and costs a slot index per host node:
not worth it at N = 4 (most nodes of these plans are host nodes), worth measuring if a host needs a large N.

**The pending cap is a flag (H4, built)**, `--max-host-pending=K`: an integer 1..=65535, default 256 (`HOST_NODES`),
one value for the whole build, in every mode (`control/host.rs` `HostOpts::max_pending`, carried onto the control-plan
thread as `--host-atoms` is; `QueuePlan::host_nodes`); the (K+1)-th pending host message answers 0, as the 257th does
at the default, and a build at 256 is the build before the flag. Rows `phab_pend` (`K` = 4, exact and trace in every
mode). A pending host node
costs `2 + P` words in hvcc mode and `3 + P` in the pd modes (`QLayout::of`: a u32 or f64 time, a target, the
payload), so the default reserves 7 KB (hvcc) to 8 KB (pd modes) of ctx at P = 5, most of a small OWL patch's ctx
(8.9 KB for 5_oscillator in hvcc mode in the prototype). OwlProgram's wrapper sends at most one message per parameter
and button per block (PdlangPatch.cpp, `ab2fbcc2`), so `--max-host-pending=16` would cover it and save 240 nodes,
6.7 KB (hvcc) to 7.7 KB (pd modes) of ctx per patch (from the layout formula; measured: OWL-PROFILING.md section 26,
"H4").

## 4. Index addressing against `pdlang_param_info`

- `receiver` is the index of an entry of type 0 (PARAMETER_IN), 2 (EVENT_IN) or 4 (RECEIVE_IN); `send` of type 1
  (PARAMETER_OUT), 3 (EVENT_OUT) or a new **type 5 (SEND_OUT)**: a host output hvcc lists no parameter for. The entries
  keep today's order (hvcc's in its key order, then pdlang's own by the name's bytes, STATE-ABI.md "Host
  parameters"), and two lists join pdlang's own: the MIDI input names a patch receives on (`__hv_notein`, ...; today
  host receivers with no entry) become type-4 entries, and the MIDI output sends (`__hv_noteout`, `__hv_midiout`, ...;
  today hash-addressed with no entry) and the `--host-send` names (section 6) type-5 entries. hvcc's own entries keep
  their indices, so `hv_getParameterInfo`'s comparison in `harness/param_vectors.py` is unchanged. A MIDI output
  send's values are hvcc's (each value as it arrives) in hvcc mode and, in the pd modes, Pd's: truncated toward zero
  and clamped as libpd's MIDI hooks receive them, `midiout` one byte per float atom (docs/DESIGN-compat.md "MIDI output
  values").
- A host maps names to indices once after `pdlang_init` (OwlProgram's `PdlangPatch.cpp` `addParameters` already walks
  the table by name and keeps a per-entry record; it stores the index where it stored the hash). The call is O(1):
  a bounds check and one rodata table from entry index to the receiver's dispatch target (-1 for an output entry), so
  the per-target compare-and-select chain of ABI 1's `pdlang_q_send` (`queue_init.rs` `build_queue_send`, measured at
  about 37 instructions per receiver on the M4; removed with `pdlang_send_message`) is gone.
- A `$0` name is one entry per instance: the compiler sees each abstraction instance's expanded name (`1002-x`,
  `1003-x`), each its own receiver, so each is its own entry with its own index. A host finds an instance's entry by
  its expanded name in `pdlang_param_info`. In libpd and pdlang mode the numbering is Pd's count: the root canvas
  1001, the k-th abstraction instance 1001 + k, depth first in file order (Pd makes a canvas environment, and a `$0`,
  for the root and each abstraction instance only, `src/g_canvas.c` 495-506 at f009fd8d; a vanilla box takes none).
  Pd's own number of the same instance is its root's number + k (Pd's counter starts at 1000, `src/g_canvas.c:2243`,
  and counts every canvas environment the host made before), so the two names differ by one constant per load, and a
  host that knows a Pd patch's `$0` names knows pdlang's. hvcc mode keeps hvcc's counter, which also counts hvcc's
  library abstractions (docs/DESIGN-compat.md "`$0`").
- **The hash field stays, informational only.** No call takes it, and no collision can arise from it. It stays because
  it costs 4 bytes of rodata per entry and nothing per message, it keeps the descriptor field-for-field equal to hvcc's
  `HvParameterInfo` (the harness's descN / descW / descD comparison), and a host ported from hvcc's API can turn its
  `HV_HASH_*` constants into indices with one pass over the table. Two exposed names with one hash are then harmless
  (the table holds both).

## 5. Results: what is refused with 0

`pdlang_send` returns 1 when the message is queued, and 0 when:
- `receiver` is out of range or names an output entry;
- `n < 0`, `n > N` (`--max-host-atoms`), or a pd-mode message holds a bang atom with `n > 1` (section 1);
- an atom of type 2 names a symbol the patch does not know (no entry in the plan's symbol table, `QueuePlan::syms`).
  The lookup is a binary search over the table's strings sorted at compile time (rodata, only in a plan that has a
  symbol table); the queue then holds the id. Until the run-time symbol pool lands (DESIGN-symbols.md section 5, step
  **S6** "open symbols"; the loop's records call it S2) an unknown host symbol is refused; then it takes the pool's
  rules (an overflow id, posted once: ESC14 Q2);
- the receiver has no method for the message's kind: a per-receiver kind mask in rodata (bang / float / list / symbol /
  each selector it takes), checked before the node is taken. Pd itself accepts such a message and its box posts "no
  method for ..." at delivery; answering 0 at the call tells the host at once and costs no code in the body. A
  deviation from libpd, recorded in docs/DESIGN-compat.md by the step that builds it;
- `--max-host-pending` messages are pending (today's 257th send).

**The kind mask (built, libpd and pdlang mode).** `pdlang_send`'s index table word of an input entry is `target | mask
<< 16` (`lower/queue_init.rs` `host_index_table`): bit `n` of `mask` (bits 16-20 of the word) is set iff the target
takes `n` floats, `n` = 0 the bang; the call checks `n <= 4`, then the bit, before it reads an atom. It replaces the
counts the table packed (`target | span << 16 | lo << 24`, which hvcc mode keeps, so its IR is unchanged). A receiver
whose bang arm was left out (section 2) has bit 16 clear. That 0 is a deviation from libpd wherever Pd would have
taken the bang: Pd delivers it and the box posts "no method for 'bang'" (or handles it), pdlang answers 0 at the call
and runs nothing (the DESIGN-compat.md text is this step's patch, beside the task's evidence). At `--host-atoms=float`
no receiver has an added arm, so bit 16 is set only for an `@hv_event` receiver (and the other receivers that took a
bang before H3a), and a bang, symbol or selector call into any other answers 0 by the mask. In a plan with a symbol
or selector arm (`--host-atoms=all`, section 2) a message whose atom 0 is a symbol is matched instead in a second
rodata table of `(target, header)` pairs, one per symbol arm (`pdlang_send.sel`, a linear scan), and a symbol atom is
looked up in the plan's symbol table by a linear search in id order, comparing bytes up to the NUL (`pdlang_q_symid`;
the tables are small, the search needs no sorted copy and no libc): a string no id has answers 0. A plan with no such
arm (every plan at `float`, and one at `all` whose receivers' boxes take no symbol) emits neither table nor the lookup:
its `pdlang_send` is the kind-mask check alone and refuses every symbol atom at once (`lower/abi.rs`
`emit_send_by_index`). From H3b the pair table holds every arm whose header is not floats only or the bang (a symbol
at any atom, and in hvcc mode a bang element among others), in every mode; a hvcc-mode plan with such an arm packs
the kind mask too (its other plans keep the count packing, and their IR is unchanged), and its `pdlang_send` takes a
bang atom at any index.

A name the patch could not make a host receiver (STATE-ABI.md "Receives that HAVE an in-patch sender", case (b)) has
no entry at all under index addressing, so the case "a known hash answered 0" disappears: the host does not find the
name. The build warns as today.

## 6. `--host-send=<name>,...`

The mirror of `--host-receive`: each named plain `[s NAME]` / `[send NAME]` (and a `;` part whose target is `NAME`)
calls `pdlang_host_send` with its type-5 index before the in-patch receivers of the name, with the message as it
leaves the box, exactly as an extern send does today (STATE-ABI.md "Host output": before the receivers, from the
dispatch, at its ts). Unchanged: an extern send (`@hv_param`, `@hv_event`, `@raw`, `@owl`) is a host output whatever
the flags; the MIDI output objects' sends are host outputs as they are today. A plain send nothing connects into is
no use of its name: it never sends (Pd has no message for it to pass on), so it gets no entry or hook and does not put
the patch on the run-time queue; a fed and an unfed send of one name use it. A send that only a message box nothing
feeds connects into (`[1( -> [s x]`) is unfed the same way. A message box's `;` part follows the same rule: it is a
use only when the box can send, when a connection enters the box or, in libpd / pdlang mode under `-fhost-gui`, when
the box is a listed `msg` box the host can click (`pdlang_box_click`, DESIGN-host-gui.md). A click runs the whole
box as Pd's `message_click` does: its local part out of its outlet, then each `;` part in order to its receiver, so
the click of an unconnected `[0 \; x 1(` sends `1` to `x`. An unconnected
`[; x 1(` without `-fhost-gui` is no use of `x`. In hvcc mode a box whose text starts with `;` (`[; x 1(`) has no
`;` part at all: hvcc's `PdMessageObject` drops the empty part before the `;` and reads `x 1` as the box's local
message, which goes out of its outlet and to no name, so even a fed one is no use; `[0 \; x 1(` has a `;` part to
`x` there. A name no send of the patch uses warns
(`unused-host-send`, as `unused-host-receive`): `no message reaches the patch's sends to this name` when the patch
has a plain send or a `;` part to it that cannot send, `no send of the patch has this name` when it has none; an
empty name is the same error as `--host-receive`'s. A send whose
messages the queue cannot represent at the hook (a run-time-length list longer than N) is refused at compile time
with the send's name. `pdlang_host_send` passes the same atoms `pdlang_host_print` does (a symbol's `s` points into
the plan's table or the pool).

**Built (H4).** `--host-send=<name>,...` in every mode and the render commands, the names added up over repeats
(`HostOpts::sends`). A plain send a message reaches, or a `;` part of a box that can send, to a listed name that no
extern send also uses (`control/host.rs` `named_host_sends`, `node_fed`, `msg_box_sends`) is a type-5 entry (merged in byte order with the MIDI output sends', `build_queue.rs`
`bq_recv_in_params`), and every message sent to the name calls the hook first (`QSim::send_to_name`, sharing the
extern parameter send's shape rule `param_host_send`): a bang or 1..=4 floats, as an extern send's call passes today;
any other message is refused at compile time, the text naming `--host-send=<name>`. Symbols and lists past 4 at the
hook stay with the hook's atom types (H5 or later). Such a patch goes to the run-time queue as an extern send's does
(`has_host_param`). Rows `phab_hsend` (libpd, pdlang: the libpd oracle binds the names, `libpd_render --sends`, and
prints each message in `host.c --sends`'s form), `phab_hsunfed` (an unfed `[s x]`: no hook, the warning) and
`phab_hsfed` (`[loadbang] -> [s x]`, audio only: the oracle binds the names after the patch loads, so its golden
misses a load-time send), `phab_hsmsgu` (an unconnected `[; x 1(`: no hook, the warning) and `phab_hsmsgf`
(`[loadbang] -> [; x 1(`, audio only, as `phab_hsfed`), `phab_hsgui` (`-fhost-gui` too: two clicks of an
unconnected `[0 \; x 1 \; x 2(`, each `L: 0` then the hook and the in-patch receive of `1`, then of `2`, vs libpd's
GUI oracle with the name bound, `libpd_gui --sends`). Under `-fhost-gui` a listed `msg` box with `;` parts is, in
libpd / pdlang mode, a `[t a ...]` at its node into each part's box (`desugar::lower_pd_sends`), the click's entry
(`hostgui.rs` `with_gui_sources`), so the click reaches every part. The unit tests
`host_send_a_clicked_box_sends_each_part` (libpd, pdlang); hvcc mode by
`host_send_flag_calls_the_hook_with_the_names_entry` (index, ts, atoms), `host_send_an_unfed_send_is_no_use` and
`host_send_a_message_box_counts_only_when_it_can_send` (every mode, with the warning's two texts), no hvcc golden (hvcc has no such flag). Not yet:
in hvcc mode a fed box with a `;` part to a listed name (`[loadbang] -> [0 \; x 1(`) is a use, so the flag puts the
patch on the run-time queue, which refuses hvcc mode's `;` remote sends (``a `;` remote send on the run-time control
queue path is not lowered``); without the flag it builds on the static schedule.

## 7. `SENT_HOST_GLOBAL_MAX` / `SENT_HOST_LOCAL_MAX`, re-evaluated

The caps (8 global, 2 `$0`-derived names that also have an in-patch sender, `control/host.rs`) bound the code a patch
pays for receivers the host may never address, at five targets each. Measured on the 54 patches (OWL-PROFILING section
26), the bodies of all of a patch's host receivers' per-count targets are a median 767 B (hvcc mode) and 1367 B
(pdlang mode) of M4 `.text` (today's build against the prototype's build with those bodies emptied), 65.0 KB and
92.8 KB summed, and one path per receiver (floats and a bang) saves 23.4 KB (hvcc) and 22.3 KB (pdlang) of that:
about a third and a quarter, not the four fifths "one body instead of five" suggests, because today's per-count
targets already share code (identical targets merge, outlined procedures are shared). So the caps' reason shrinks but
does not go: **drop the per-name caps for names the user exposed by name** (an attribute or `--host-receive=NAME`: the
user asked for them, and the queue's own bounds, `MAX_QUEUE_TARGETS` and `MAX_QUEUE_STMTS`, still refuse a plan that
is too big, with their causes); **keep 8 / 2 for `--host-receive-all`**, where nobody chose the names. The step that
builds it re-measures FascinationMachine V (STATE-ABI.md: 38096 -> 49136 B with its 18 buses admitted at today's
cost).

**Built (H4).** `control/host.rs` `split_sent_host` admits every sent receive when the build exposes receives by name
(`host_receives()` is `Some`: only the named ones reach it), and applies 8 / 2 under `--host-receive-all` (`None`), as
before; a plan the admitted receivers make too big is built again without them, each left out with the queue's cause
(`build_queue_hosts`). Measured, FascinationMachine V's thumbv7em object `.text` with all 17 of its sent buses named
(`--host-receive=1001-intensity,1002-artic-r,...`): hvcc mode 22496 B (20036 under `--host-receive-all`, 19242 with
none exposed), pdlang mode 41232 B (36976, 35182). Unit test `hostall_cycle94_tests`
`sent_receives_exposed_by_name_are_not_capped`; the `hvfpar-h94*-hvcc` rows (`--host-receive-all`) keep their caps.

## 8. What `-fhost-gui` (478a4fad) reuses

`-fhost-gui` exposes every GUI and message box by box index with `pdlang_gui_input(ctx, index, delay_ms, atoms, n)`,
`pdlang_box_click(ctx, index, delay_ms)` and the `pdlang_host_gui(ctx, index, ts, atoms, n)` import. It reuses: the
atom type and the call's argument order; the node header and payload layout of section 3 (a GUI input is a host node
whose target is the box's "user action" body); index addressing with an O(1) rodata table and the out-of-range answer
0; the kind mask (a box without IN answers 0); the symbol lookup and its S6 rule; the pending cap; `pdlang_send`'s
timing (sample-accurate in pdlang mode). It adds its own table (`pdlang_box_info`, box ids, no hash) beside
`pdlang_param_info` instead of new entry types in it, and its display output's coalescing (one call per box per
`pdlang_process`) is the import's, not the queue's. The design here leaves room for it by keeping the dispatch target
of a host node a plain target id (a GUI's input body is one more target kind) and the header's kind bits general.
Its design and build plan are docs/DESIGN-host-gui.md: the box table (section 2), each class's user action and
displayed value in Pd's source (section 3), the input target, display store and report (section 4), the libpd oracle by
box index (section 5) and the steps G0-G4 (section 6).

## 9. Build plan

Each step is one Worker task of about 100-150 tool calls. The 108 tracked files that name `pdlang_send_message` or
`pdlang_host_send` (main 19c04b2a, `git grep -l`) fall into the groups each step lists. The issue's DONE WHEN rows
(tests/ host events, each against libpd in libpd and pdlang mode and hvcc's API in hvcc mode) are added where named.

**H0 (built).** Host events with atoms in the test suite: `tests/events.h` reads a
`<frame>[+<delay ms>] msg <receive> <atom>...` line of 1..16 typed atoms `f:<v>` / `s:<sym>` / `b` (a leading `s:` atom
is the selector in the pd modes; `tests/README.md` "Host events"); `tests/host.c` sends a float-only or one-bang `msg`
through `pdlang_send_message` and fails any other with "needs host ABI 2" (exit 3); `tests/oracle` sends them with
libpd's `libpd_message` / `libpd_finish_list` / `libpd_symbol` and hvcc's typed `HvMessage`. The probes are
`tests/patches/hostabi/`, their pdlang rows in `tests/cases/hostabi.mk` not yet enabled (an `#off` prefix per line):
the `$0` instance names step enabled `phab_dollar0`, H3 enables the rest. `harness/param_vectors.py` is not part of it (the suite is the oracle).

**H1 (after the seam's queue codegen task: it owns the queue files).** One dispatch target per receiver, ABI 1
unchanged: the header word and payload of section 3 with floats and bang only, the run-time branch, the class list
methods with a run-time length (section 2), host-reachable cold inlets as cells. Files: `control/build_queue.rs`,
`control/qsim.rs`, `control/host.rs`, `control/queue.rs`, `control/plan.rs`, `lower/queue_init.rs`,
`lower/queue_gen.rs`, and the ~25 JIT unit tests in `crates/pdlang-codegen/src/lower/` that send host messages
(`host_input_tests.rs`, `host_param_tests.rs`, `hvqueue_cycle121_tests.rs`, `pdqueue_cycle122_tests.rs`,
`pdsample_cycle124_tests.rs`, ...), whose expectations must not move. Gates: `quick`, `full`'s plib / plibpd /
fmpd / pdref legs unchanged; irdiff in every mode differs only in rows with host receivers (named); the M4 / M7
`.text` table of OWL-PROFILING section 26 re-measured (the step's own AFTER numbers).

*H1 is built* (OWL-PROFILING section 26, "The built step"): one target per host receiver in every mode, the header
after the atoms (section 3), `pdlang_q_send` selecting the target by the hash and answering 0 for a count it has no arm
for. The body is an `If` chain on the header's bits with one arm per count (1, 2, 3, 4 floats, then the bang of an
`@hv_event` receiver); each list arm is the list sent into the receives, the queue's per-class list method at that
count (what the per-count targets compiled), so no message's behaviour moves and no cold inlet becomes a cell. Not
built, and the rest of the size the prototype measured: the run-time-length list method that would share a list's
first hop with the float arm. A host receiver is still charged one target slot per count against
`MAX_QUEUE_TARGETS` (`QSim::targets_full`), so a plan is refused, or leaves its sent receives out, exactly where it was
before. Summed `.text` -0.6% to -1.4% on the 54 patches; ctx +1 KB median.

**H2 (after H1).** The ABI 2 entry points: `pdlang_send` (index, atoms; floats and bang), `pdlang_host_send` with the
index, `PDLANG_CTX_ABI 2`, the type-4 MIDI input and type-5 entries, the O(1) index table, the kind mask, the static
inline wrapper. Files: `lower/abi.rs` (the entry point, section 5), `lower/build.rs`, `compile.rs`, `lower.rs`,
`crates/pdlang-control/src/control/params.rs` / `libs.rs` / `desugar.rs`, `crates/pdlang-driver/src/driver/header.rs`
(and `include/pdlang.h` regenerated), `opts.rs`, `driver/tests.rs`, `lib.rs`; the shims `harness/pdlang_param_shim.c`,
`pdlang_midi_shim.c`, `pdlang_render_shim.c`, `harness/owl/pdlang_owl_shim.c`, the bench driver (now the loop repo's
`pdlang-tools/bench/bench_pd_driver.c`); `tests/host.c`; `examples/host-c/`. Rows: the existing host-event rows unchanged through the new call; new rows float,
bang, index out of range (0), a `$0` receive in two instances. The historical `harness/testdata/*/corpus-errors.master*.txt`
and the `harness/testdata/<topic>-cycleNN/` probes that only mention the old names in comments or quotes stay as they
are (they record what was measured then). Probably two tasks: H2a the compiler and header, H2b the shims, examples and
the harness's Python drivers (`harness/midi_vectors.py`, the loop repo's `pdlang-tools/bench/bench_pd.py`, `test_plib.py`, `aeabi_census.py`,
`harness/forms/*`).

H2 is split into two steps. **H2a (built)** is additive: every module that exports `pdlang_send_message` also exports
`pdlang_send(ctx, receiver, delay_ms, atoms, n)` by descriptor index (floats, and a bang as `n == 0` only where
`pdlang_send_message` takes one, an `@hv_event` receiver), declared in `include/pdlang.h` beside the old call, which
stays exported and unchanged, with `PDLANG_CTX_ABI` 1 (STATE-ABI.md "Host message input", "By descriptor index"). The
index table is section 4's: one rodata word per entry, its target and the counts the target takes, or -1. Both calls
queue through one shared function (`pdlang_q_push`, ctx ABI only), so the queueing code is in the object once; the
kind mask of section 5 is not built (a count the target does not take answers 0, as before). `tests/host.c` sends
every name-addressed event through `pdlang_send`; the suite's hash-addressed events (the `0x...` receives of
`cases/hvmidi.mk`, to `__hv_notein` and the other MIDI receivers) stay on `pdlang_send_message`, because those
receivers have no descriptor entry until H2b, which is why H2a keeps the old call. A `!<target>` event (tests/events.h)
is one the host expects refused; `cases/hostabi.mk`'s `phab_range` (an index out of range) and `phab_outidx` (an output
entry's index) are its rows. Measured (OWL-PROFILING section 26, "H2a"): the 54 patches' summed M4 object `.text`
grows by 1.9% (hvcc) and 1.2% (pdlang), the new entry point, which the OWL link keeps (pdlang emits one `.text`
section, so `--gc-sections` cannot drop it). `phab_dollar0` stayed `#off` in that step (its instance names differed
from Pd's; the `$0` instance names below settle them).

H2b is split in two as well. **H2b1 (built)** is additive too, with `pdlang_send_message` exported and unchanged and
`PDLANG_CTX_ABI` 1: every host receiver has a type-4 entry, the MIDI input names (`__hv_notein`, ...) included, merged
into the type-4 entries in byte order of the name (STATE-ABI.md "Host parameters"), so a MIDI-input-only module now
exports `pdlang_param_info` and `pdlang_send` reaches every host receiver by index. The index table's 16-bit target
field is checked against `MAX_QUEUE_TARGETS` (a static assertion in `control/params.rs`, an assert where the table is
packed). Every C host in the tree sends through `pdlang_send`: `tests/host.c` (a `0x<hash>` event goes to the input
entry with that hash; one whose hash no entry has is skipped, as hvcc drops it, and counted on stderr), the param, MIDI
and OWL shims and the bench driver (each `send <hash>` line to the index of the input entry with that hash, so their
Python drivers still write hashes) and `examples/host-c/main.c`. Measured: OWL-PROFILING section 26, "H2b1".
H2b2 is split in three. **H2b2-out (built)** is the output half and the ABI number: every MIDI output send name of the
expanded patch (`__hv_noteout`, ..., `__hv_midiout`, `__hv_midioutport` (hvcc mode only: the pd modes' `midiout` passes
its port with each byte, `__hv_midiout` `<byte> <port>`, STATE-ABI.md "MIDI sends"), a MIDI output object's or a user's
`s __hv_<x>out @hv_param`) has a type-5 entry, placed after the type-4 entries in byte order of the name (not merged
with them: input and output entries stay two lists; hvcc's entries and the type-4 ones keep their indices; STATE-ABI.md
"Host parameters"), and `pdlang_host_send(ctx, send, ts_samples, atoms, n)` passes the index of the send's output entry
(type 1 / 3 for an extern send, 5 for a MIDI output send) and float `pdlang_atom`s (a bang `n == 0`), so `PDLANG_CTX_ABI`
is 2. The control plan keeps the hash in `QStmt::HostSend` (the reference machine's trace and the control tests are
unchanged); the lowering maps it to the entry's index. Every C hook in the tree takes the index: `tests/host.c` prints
the entry's hash, so its traces still compare with the hvcc oracle's; the MIDI shim selects its line by the entry's
hash; the param and OWL shims print the entry's name. `pdlang_send_message` stayed exported and unchanged in that step.
Measured: OWL-PROFILING section 26, "H2b2-out". **H2b2-tests** (beside it) moved the JIT unit tests that sent through
`pdlang_send_message` to `pdlang_send`.

**H2b2-rm (built)** removes `pdlang_send_message` from the ABI. No module exports it; `include/pdlang.h` (generated from
`driver/header.rs`) defines section 1's `static inline` wrapper in its place (the INDEX, float atoms, at most
`PDLANG_SEND_MESSAGE_MAX` = 16, then `pdlang_send`), and `examples/host-c/main.c` makes one call through it. With the
hash dispatch goes its target select, `pdlang_q_send`: hvcc mode's `__hv_bang~` post (the `bang~` of
DESIGN-control-runtime.md) calls `pdlang_q_push` with the `__hv_bang~` target chosen at compile time, in the ctx and the render ABI, so
`pdlang_q_push` is the one queueing function. The JIT and driver tests send through `pdlang_send` (a hash event goes to
the input entry with that hash; hvcc's answer 1 for a hash no receiver has has no index, so those events left the tests
that had them), and `hr_target` finds a host receiver by its descriptor entry's word in `pdlang_send`'s index table.
Decisions (Planner 347): a MIDI output send keeps its type-5 entry in every mode, since hvcc's own extern metadata
drops the MIDI output sends from its out parameters (hvcc/compiler.py `filter_midi_from_out_parameters`; MO15 in
`35ea9b65:harness/evidence/midiout-cycle89/hvcc_quotes89.txt`): the suite's hvcc oracle (`tests/oracle/hvcc_meta.py`)
applies that filter too, and `cases/hostabi.mk`'s `phab_midiout` row checks the descriptor of a patch with MIDI output
and parameters against hvcc's (`harness/param_vectors.py` `write_meta`, part of the hvcc reference store's code key,
keeps listing them); `PDLANG_CTX_ABI` stays 2 (ABI 2 has not been released); the descriptor's `hash` field stays,
informational; the Python drivers (the loop repo's `pdlang-tools/bench/bench_pd.py`, `harness/aeabi_census.py`, `harness/owl/devtest/devtest.py`)
keep writing hashes, which their C hosts map to an index through `pdlang_param_info`. Measured: OWL-PROFILING section 26,
"H2b2-rm". The OwlProgram wrapper (`PdlangPatch.cpp`, D6) is the operator's to move to `pdlang_send` by index
(`harness/owl/README.md`).

**The `$0` instance names (built).** libpd and pdlang mode count `$0` as Pd does (section 4): the root 1001, each
user-abstraction instance the next number, no hvcc library cost (`crates/pdlang-front/src/pdtree.rs`
`Expander::expand`; hvcc mode unchanged). A host's `$0` name then differs from Pd's by one constant: the suite's libpd
oracle (`tests/oracle/libpd_render.c` `map_dollar_zero`) adds `libpd_getdollarzero(patch) - 1001` to an event's
receive name led by a number 1001..1999 and `-`, so a `.events` file names pdlang's numbering, the host's view.
`cases/hostabi.mk`'s `phab_dollar0` (two instances, `1002-x` / `1003-x`) and `phab_dz_root` (a root `$0-y` beside one
instance, `1001-y` / `1002-x`) pass exact and trace in both pd modes; their events are floats only (a bang into a
plain `$0` receive came with H3a). **Next:** H3. `--host-send=` (section 6) stays H4's.

**H3 (after H2).** Symbols, selectors, lists: the symbol lookup in `pdlang_send`, the selector methods per first-hop
class, lists up to N in the pd modes and hvcc mode. Rows (the rest of DONE WHEN): symbol, a list longer than 4 (with
`--max-host-atoms=8`; the default answers 0, its own row), a selector message, an unknown symbol (0 until S6). Files:
`control/qsim.rs`, `control/build_queue.rs`, `lower/queue_init.rs`, `tests/cases/*.mk`, `tests/patches/hostabi/`.

H3 is split in two: **H3a**, the pd modes (libpd, pdlang), and **H3b**, hvcc mode's typed elements (a bang among other
atoms, `phab_hvbang`; an hvcc-mode bang into a non-`@hv_event` receiver) and, in every mode, a symbol after the first
atom (`1 x 2`, `foo 1 bar`). Lists longer than 4 and `--max-host-atoms` stay H4's. Decisions (Planner 349): hvcc
mode's IR and output stay identical in H3a; a symbol atom is looked up in the plan's static symbol table
(`QueuePlan::syms`), a string not in it or any symbol in a plan with no table answering 0 until S6; one arm per message
kind a receiver's first-hop boxes take, built only when it compiles, never a compile refusal (section 2); the kind mask
replaces the counts the index table packed (section 5); a Pd "no method" message answers 0 (a DESIGN-compat.md text);
H3a is built in three parts, (1) the bang, (2) the symbol lookup and `symbol S`, (3) selectors, and stops after part
(1) if a receiver's bang arm adds more than 2% to a gated OWL patch's pdlang-mode M4 `.text`.

**H3a part (1) (built).** The bang into every pd-mode host receiver and the kind mask (sections 2 and 5); row
`phab_h3bang` (a bang into a plain `@hv_param` receive, exact and trace against libpd in both pd modes). Measured
(OWL-PROFILING section 26, "H3a"): the bang arms add more than 2% of pdlang-mode M4 `.text` to 13 of the 54 gated OWL
patches (at most +11.2%, addi_seq; summed +0.82%), and parts (2) and (3) more (summed +2.65%, 32 of the 54 past 2%,
`pdlang_send` from about 140 B to about 700 B with the symbol lookup). OWL's hosts (PdlangPatch.cpp, the OWL shim) send
its parameter receivers floats only, so those arms are code no OWL host reaches: hence the flag below.

**H3a parts (2) and (3) (built), behind `--host-atoms=float|all`.** The operator's decision (ESC48): one build-wide
flag, no per-receiver attribute; the default `all`, because a Pd receive accepts any message, which pd-editor and libpd
compatibility expect. `all` is part (1) plus parts (2) and (3) (sections 2, 3 and 5; rows `phab_h3sym`,
`phab_h3route`, `phab_h3notab`); `float` builds a receiver what it was before H3a, its floats, and a bang only as an
`@hv_event` receiver, with part (1)'s kind mask in the index table (row `phab_h3float`). An OWL build passes
`--host-atoms=float`; putting it in OwlProgram's build is the operator's change (D6; `harness/owl/README.md`).
Measured (OWL-PROFILING section 26, "H3a"): the 54 gated patches' pdlang-mode M4 `.text` at `float` against the build
before H3a, and at `all`. **Next:** H3b (hvcc mode's typed elements, and a symbol after the first atom in every mode).

**H3b (built).** At `--host-atoms=all`: hvcc mode's bang into every receiver and typed element lists into a receiver
of `[print]`s (section 2, "What is built in hvcc mode"); in the pd modes a symbol after the first atom (section 2's
last item; its id in its own word, section 3). The new arms of a receiver are tested one after another after its
chain, in chains of at most 16 (`build_queue.rs` `HOST_ARM_GROUP`, `QTarget::host_arm_hdr`), so a receiver's dispatch
nests no deeper than before plus 16. Rows: `phab_hvbang-hvcc`, `phab_print-hvcc`, `phab_h3late` (libpd, pdlang; its
hvcc row is off). At `float` every mode's IR is unchanged. Measured (OWL-PROFILING section 26, "H3b"): the 54 gated
patches' summed M4 `.text` at `all` +2.09% (hvcc) and +1.68% (pdlang) on the build before H3b, at `float` equal in both
modes. Not built, for H4 or later: typed elements into a hvcc receiver feeding anything but `[print]`s (a `route`, a
message box, `unpack`, `[symbol]`: `phab_route-hvcc`, `phab_selector-hvcc`, `phab_unpack-hvcc`, `phab_symbol-hvcc`,
`phab_h3late-hvcc` stay off) without compiling the continuation once per element list; a pd-mode `list`-led message;
lists past 4 atoms. **Next:** H4 (`--max-host-atoms`, `--host-send`, `--max-host-pending`).

**H4 (flags; the parsing part can run beside the seam).** `--host-send`, `--max-host-atoms`, `--max-host-pending`, the
`SENT_HOST_*` change of section 7: `opts.rs`, `control/host.rs`, `control/build_queue.rs`, `docs/CLI.md`,
`docs/DESIGN-compat.md`; rows for a `--host-send` output in each mode and a full pending cap.

**H4 parts (a)-(c) (built).** Decisions (Planner 352): each flag one value for the whole build, carried onto the
control-plan thread with the host settings (`control/host.rs` `HostOpts`, `with_host_opts`), taken by the public driver,
the render commands and `dev queue-diag`; at every default no mode's object moves. (a) `--max-host-pending=K`, 1..=65535,
default 256 (section 3; row `phab_pend` in every mode, the suite's `HOST_PENDING` argument). (b) `--host-send=<name>,...`
(section 6; floats and a bang at the hook, `unused-host-send`; row `phab_hsend` in libpd and pdlang mode, the suite's
`HOST_SEND` argument, the libpd oracle binding the names; hvcc mode by unit test). (c) no per-name cap for a receive
exposed by name, 8 / 2 kept for `--host-receive-all` (section 7). Measured: OWL-PROFILING.md section 26, "H4".

**Queue init as loops (built, before part (d)).** `pdlang_init_blocks` set each queue node with code per node (its
time, next link and target, one store each, and every payload word), so with `--max-host-pending`'s 256 host nodes the
init was most of a small patch's code. Now node 0 (the loadbang node) is set straight-line and nodes 1..n in one loop
in every mode (`queue_init.rs` `nodes_init`, a loop the optimiser may not unroll, `counted_loop`; the free list's
last link is a select in the loop), so the code no longer grows with the node count; no layout, size or behaviour
moves (decision, Planner 353). `pdlang_init_blocks` on thumbv7em for `phab_list6` at `--max-host-pending=256` / `16`,
before -> after: hvcc 3236 / 228 -> 152 / 120 B, libpd 2868 / 348 -> 244 / 212 B, pdlang 3100 / 572 -> 476 / 452 B
(no new libc call: the objects' undefined symbols are a subset of before). The 54 gated OWL patches' summed M4 object
`.text` at the defaults, base (99806477) -> after: hvcc 564507 -> 388271 B (-31.2%; every patch smaller, by 2708 B
(Kick_Drum, -37.5%) to 4312 B (TralfamadorianDelay), median -3096 B; 5_oscillator 7877 -> 4717), libpd 874446 -> 795646 B
(-9.0%; 31 patches smaller, median -2364 B, at most -2624 B, FmDroneDelay), pdlang 906838 -> 826086 B (-8.9%; 31
smaller, median -2592 B, at most -2640 B, Wavefolder -34.6%). The 23 pd-mode patches that do not move have a delay,
whose pooled plan already set nodes 1..n in a loop. No patch grows (node 0's payload words are set after the loop in a
pooled plan, as before, and before it otherwise, the smaller code each way). Per patch: OWL-PROFILING.md section 26,
"Queue init as loops"; the loop's `.10km/evidence/cycle353-worker1-pka0acy4/h4d1/` (`probe_init.sh`, `measure_owl.sh`,
`sum_owl1.txt`). Gates: `tests`, `plibpd-gate`, `fmpd-gate` PASS with main's verdicts.

**H4 part (d) (built): `--max-host-atoms=N`**, an integer 1..=12, default 4, one value for the build in every mode
(`control/host.rs` `HostOpts::max_atoms`, carried onto the control-plan thread with the other host settings; the public
driver, the render commands and `dev queue-diag`; docs/CLI.md). A host target's atom words are N (`QTarget::npay`; the
header in word N, `QTarget::host_hdr_word`; `QueuePlan::host_atoms`), its float list arms 1..N, a selector's 0..N-1
floats, and `pdlang_send` answers 0 for `n > N`; the target budget charges N slots a receiver (one per count, as
before). Past 4 a symbol atom 0's id is in word 0 (section 3). At the default every object is the build's before the
flag: the 54 OWL patches' thumbv7em objects and the `tests/patches/hostabi/` patches' native objects are byte-identical
in every mode (225 objects, `cmp`, the loop's `.10km/evidence/cycle353-worker1-pka0acy4/h4d2/cmp_objs.sh`). Rows:
`phab_list6` at `HOST_MAX_ATOMS.phab_list6 := 8` in every mode (two 6-float `msg` and one 6-float `list`, exact and
trace), `phab_list6d` (the same patch at the default: its 6-atom events `!`, its 4-, 2- and 3-float events printed);
unit tests `max_host_atoms_is_parsed` (`driver/opts.rs`) and `max_host_atoms_takes_a_selector_past_4_atoms`
(`lower/abi/send_index_tests.rs`: `foo` with 5 floats and `set` with 7 into `[route set foo]` at N = 8, the arms found by
header and word 0's id). Not built: a symbol after the first atom past 4 atoms and hvcc mode's longer typed element
lists (their arm counts grow exponentially with the length; a run-time-length list method would lift it). **Next:** H5.

**H5 (last).** The documents: docs/STATE-ABI.md's two host sections rewritten for ABI 2 (another task's file this
cycle), `docs/USER-GUIDE.md`, `docs/CLI.md`, `docs/DESIGN-control-runtime.md`'s host notes, `ci/README.md`; the
OwlProgram wrapper's patch for the operator (D6: `PdlangPatch.cpp` stores the index, calls `pdlang_send`, matches
`hostSend` on the index) in that step's evidence.

**H5 (built), with every entry point in every object (operator request 4dd86ff3).** Every ctx object defines the ten
entry points of `include/pdlang.h` in every mode and target and under `--symbol-prefix`; one the patch does not use
is a stub (STATE-ABI.md "Entry points": `pdlang_num_inputs` 0, `pdlang_ctx_max_sr` `INT32_MAX` without a delay line,
`pdlang_send` refusing every call, `pdlang_param_info` of 0 entries, `pdlang_process_in` of a patch without `adc~`
calling `pdlang_process`, `pdlang_process` of one with `adc~` running `pdlang_process_in` on silence), so a host
declares them plainly and links any patch: the weak fallbacks are gone from `tests/host.c` and the param, MIDI and
OWL shims (the loop repo's `pdlang-tools/bench/bench_pd_driver.c` keeps its weak `pdlang_send` / `pdlang_param_info`: it also builds hvcc's
engine). No signature changed, so `PDLANG_CTX_ABI` stays 2. `pdlang_init` calls `pdlang_init_blocks` without
inlining it (a `noinline` call site), so an object holds the block init once (OWL-PROFILING.md "pdlang_init calls
pdlang_init_blocks"). STATE-ABI.md's "Host message input" and "Host output", the user guide and CLI.md describe ABI 2
throughout (index addressing, `pdlang_atom`, `--host-atoms`, `--max-host-atoms`, `--max-host-pending`, `--host-send`).
The OwlProgram wrapper's patch (`PdlangPatch.cpp`: the index through `pdlang_param_info`, `pdlang_send`, `hostSend`
by the send's index, no weak fallbacks and no ABI 1 declarations) is in the loop's evidence for the operator (D6).

Order: H0 -> H1 -> H2 -> H3 -> H4 -> H5; H0 and H4's flag parsing beside the seam. The operator decides before H1
removes the per-count targets only if a device measurement contradicts section 26's static result (the general path
costs fewer instructions per 1-float message and 2.6-4.8% less summed `.text` on the 54 patches, smaller on 48 to 54
of them per mode and CPU; what it costs is about 1 KB of ctx).
