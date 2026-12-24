# DESIGN — typed diagnostics (`Diag`)

Status: a classification and a build order; its step 1 is built (section 3), the rest is not. Every error and warning the control and lowering
layers return is counted below by where it is raised, by the code the driver names it with and by where the driver
reads its text back, so that `Diag` (a refusal with its code, node and other fields, returned by `control` and `lower` and
printed exactly as today's text; `docs/ARCHITECTURE.md` 3.2 row O14) can be built one step at a time, each step
behaviour-preserving. Measured on the tree of 2026-12-14.

## 1. What was counted

Non-test code is `crates/` and `src/` with the test files left out; each `git grep` below is summed over its files:

```
git grep -h '<pattern>' -- <dirs> ':!*_tests.rs' ':!*/tests.rs' ':!*/tests/*' | wc -l
```

The counts of 1.2 and 1.3 also leave out comment lines and a file's trailing inline test module (`#[cfg(test)] mod`),
and read each Rust string continuation (a `\` at a line's end) as one line with the next, so a text split over source
lines is found where it starts.

### 1.1 The error type at the layers' boundaries

| Pattern | control | codegen | driver | front | `src/` | all |
|---|---|---|---|---|---|---|
| `Result<.*, String>` (lines) | 612 | 229 | 33 | 9 | 0 | 883 |
| `-> Result<.*, String>` (return types) | 603 | 211 | 33 | 8 | 0 | 855 |

At the measurement the lowering's refusal reached the driver as `compile::Failure::Lower(String, LoadInfo)`
(`crates/pdlang-codegen/src/compile.rs:493`; a `Diag` since step 1); the loader's as `LoadError::Refused(Vec<String>)`, each string already
`<file>:<line>:<col>: error: <message>` (`crates/pdlang-front/src/pdtree.rs:976`). The typed errors are at the edges
only: `ParseError`, `LoadError`, `ExprError` (`crates/pdlang-front/src/expr.rs`, flattened to text by its `render`, which
appends an `[expr-at <atom>:<offset>]` marker the driver reads back, `expr.rs:79`, `:100`), the lexer's `pdlex::Diag`
(`crates/pdlang-front/src/pdlex.rs:114`: severity, file position, code, message), the driver's `UsageError` and
`Diagnostic`, and the control layer's `Warning` (1.5).

### 1.2 The refusal texts, by raising file

A raising site is an `Err(` whose argument is not a lone name (`Err(e)` passes a value on): 1,457 in non-test code
(control 993, codegen 325, front 75, driver 64). Most of them make their text through a helper that writes the node
the text is about first, `` control: `<class>` (node <N>): <what> ``:

| Helper | Where | Calls |
|---|---|---|
| `cerr(n, what)` | `crates/pdlang-control/src/control/msg.rs:171` | 631 (`Err(cerr(`, control only) |
| `ext_err`, `pd_array_refusal`, `listbox_err`, `err` (samplerate), `targets_refusal` | `control/params.rs:132`, `control/prims.rs:1243`, `control/hostgui.rs:1444`, `control/samplerate.rs:34`, `control/build_queue.rs:367` | 14 `Err(pd_array_refusal(`, 13 `Err(ext_err(`, 5 `Err(listbox_err(`, 5 `Err(targets_refusal(` |
| `refuse`, `refuse_hv`, `refuse_hvw`, `refuse_w` (`tabsend~` / `tabreceive~`) | `crates/pdlang-codegen/src/lower/eval/tabsig.rs:148`, `:406`, `:640`, `:1067` | 89, 18, 11, 10 |
| `err(n, what)` | `lower/switch.rs:357`, `lower/unit/region.rs:561` | 48 (`Err(err(`: 14, 34; the name's other 38 calls are `samplerate.rs`'s 3, the `expr` folders' 19 and the driver's usage errors' 16) |

The rest write their text in place:

| Pattern | control | codegen | front | driver |
|---|---|---|---|---|
| `Err(format!(` | 164 | 176 | 9 | 18 |
| `Err("` | 42 | 2 | 0 | 4 |
| `map_err(\|e\| format!(...))` (a text that wraps another) | 13 | 12 | 0 | 15 |

By file, the control and codegen files with the most raising sites (and their `-> Result<_, String>` return types):
`control/qsim.rs` 193 (113), `control/sim.rs` 127 (62), `lower/eval/tabsig.rs` 101 (23), `control/plan.rs` 77 (28),
`control/ext.rs` 68 (27), `control/prims.rs` 55 (25), `control/text.rs` 50 (73), `lower/delay.rs` 48 (24),
`lower/resolve.rs` 45 (37), `control/build_queue.rs` 41 (39), `lower/unit/region.rs` 35 (9), `control/params.rs` 34
(11), `control/ext_q.rs` 33 (12), `control/timed.rs` 33 (16), `control/symvals.rs` 32 (38); `Err(` is in 40 control
files and 20 codegen files.

### 1.3 The refusal texts, by code

The driver names a lowering or loader refusal by its words: `crates/pdlang-driver/src/driver/codes.rs` `RULES` (line
44) lists 39 codes with 249 fragments, the first rule with a fragment in the text wins, the run-time queue's cause (the
part after `; the run-time control queue refuses it: `) is read before the static refusal it is joined to (`classify`,
line 465), and a text no rule names is `refused` (`FALLBACK`, line 15). `assign` (line 483) runs it on every diagnostic
made with the generic codes `lowering` / `refused`: the lowering's (`diag.rs:926`, `:1177`) and the loader's
(`mod.rs:874`). Two more codes come from the lowering's text in `diag.rs` itself: `unsupported-class` (`is driven by`,
`diag.rs:940`; one raising site, `lower/resolve.rs:852`) and the flat patch's `bad-connection` (`connects to inlet`,
`diag.rs:990`; `lower/build.rs:220`, `:259`). The codes are documented one row each in `docs/DIAGNOSTICS.md`.

Each fragment was looked for in every non-test source line (a `ctl::NAME` fragment as the lines naming `NAME`): a
code's **text lines** are the lines holding one of its fragments; its **sites** are those text lines that define no
constant plus every line naming a constant one of them defines (`const NAME: &str = "..."`, the place a code would be
set). 645 lines hold a fragment; 38 of them hold fragments of two codes, where `classify`'s rule order decides. 9
fragments are on no source line (texts put together by `format!` from parts: `.desc: descriptor of `` ` ``,
`conflicting input parameter names`, `conflicting input event names`, `"couldn't find named array"`, `"no such table"`,
`is out of scope (from object`, `is connected to a control inlet of`, `through the identity object`, `needs hvcc's
libs/pd/metro.pd`). **Suite checks** are the compliance suite's `refused <text>` checks whose text `classify` names
with the code (rows: the rows those checks are recipes of); a check pins a fragment of the message, so a check whose
fragment holds none of the code's words counts under `refused`.

| Code | Text lines | Sites | Files | control / codegen / front lines | Suite checks (rows) |
|---|---|---|---|---|---|
| `garray-method` | 1 | 6 | 1 | 1 / 0 / 0 | 0 (0) |
| `hvcc-ir-object` | 1 | 1 | 1 | 0 / 0 / 1 | 7 (7) |
| `old-dial` | 1 | 2 | 1 | 1 / 0 / 0 | 6 (9) |
| `reblock` | 1 | 3 | 1 | 0 / 1 / 0 | 1 (2) |
| `control-source` | 1 | 1 | 1 | 1 / 0 / 0 | 4 (6) |
| `external-method` | 2 | 2 | 2 | 1 / 1 / 0 | 0 (0) |
| `no-output` | 2 | 2 | 1 | 0 / 2 / 0 | 3 (4) |
| `outside-scope` | 2 | 2 | 1 | 0 / 0 / 2 | 68 (136) |
| `hvcc-unknown-class` | 2 | 2 | 2 | 1 / 0 / 1 | 131 (131) |
| `control-target` | 2 | 2 | 2 | 2 / 0 / 0 | 78 (181) |
| `undriven-signal-edge` | 3 | 4 | 2 | 3 / 0 / 0 | 4 (4) |
| `ext-descriptor` | 3 | 3 | 2 | 2 / 0 / 0 | 0 (0) |
| `toplevel-lets` | 3 | 3 | 2 | 1 / 0 / 2 | 9 (11) |
| `runtime-value` | 3 | 13 | 1 | 3 / 0 / 0 | 4 (5) |
| `mixed-inlet` | 4 | 5 | 3 | 2 / 2 / 0 | 12 (12) |
| `list-function` | 5 | 5 | 2 | 3 / 0 / 2 | 18 (19) |
| `signal-into-control` | 5 | 8 | 5 | 4 / 1 / 0 | 18 (40) |
| `io-channel` | 6 | 6 | 2 | 0 / 6 / 0 | 7 (7) |
| `runtime-symbol` | 8 | 13 | 3 | 8 / 0 / 0 | 3 (6) |
| `time-unit` | 8 | 9 | 5 | 6 / 0 / 0 | 3 (5) |
| `message-loop` | 9 | 17 | 2 | 9 / 0 / 0 | 5 (7) |
| `bad-connection` | 9 | 9 | 7 | 4 / 2 / 2 | 3 (3) |
| `signal-bus` | 9 | 9 | 1 | 0 / 9 / 0 | 10 (23) |
| `queue-class` | 9 | 43 | 3 | 9 / 0 / 0 | 99 (205) |
| `host-parameter` | 10 | 21 | 3 | 10 / 0 / 0 | 14 (14) |
| `no-table-name` | 11 | 13 | 5 | 9 / 2 / 0 | 32 (67) |
| `soundfiler` | 13 | 19 | 3 | 13 / 0 / 0 | 1 (2) |
| `symbol-value` | 15 | 44 | 7 | 15 / 0 / 0 | 17 (20) |
| `send-receive` | 17 | 29 | 8 | 15 / 0 / 2 | 15 (16) |
| `table-access` | 20 | 30 | 5 | 10 / 10 / 0 | 22 (34) |
| `delay-line` | 20 | 20 | 4 | 2 / 18 / 0 | 24 (30) |
| `message-into-signal` | 20 | 25 | 7 | 6 / 14 / 0 | 26 (35) |
| `hvcc-graph` | 22 | 35 | 8 | 8 / 14 / 0 | 22 (22) |
| `hvcc-undefined` | 38 | 66 | 7 | 34 / 0 / 4 | 28 (30) |
| `no-method` | 55 | 103 | 20 | 51 / 0 / 4 | 15 (30) |
| `static-schedule` | 61 | 85 | 11 | 59 / 0 / 1 | 43 (55) |
| `class-not-lowered` | 65 | 65 | 7 | 21 / 44 / 0 | 25 (37) |
| `hvcc-port` | 83 | 83 | 21 | 67 / 13 / 3 | 30 (31) |
| `bad-argument` | 134 | 186 | 34 | 93 / 28 / 9 | 111 (159) |
| all 39 | 645 lines | 994 | | | 918 (1,405) |
| `refused` (no rule) | | | | | 132 (249) |

A few text lines of the driver hold a fragment too (4 of `bad-argument`, 2 of `time-unit`, one each of
`ext-descriptor`, `bad-connection`, `static-schedule`): the driver's own words, not refusals of the layers.

**The codes are the families, with three limits.** A code's texts come from 1 to 34 files and a file raises up to 12
codes (`control/plan.rs` 12, `pdtree.rs` 11, `control/sim.rs` 10, `control/msg.rs` and `control/timed.rs` 9), so a
family is a code (or a few small codes) across every file that raises it, never a file. Its sites are reached only once
the path from them to the driver carries a `Diag` (2.5): the per-crate type switch comes first (section 3, steps 1-5).
And 38 lines hold two codes' words, so a site's code is the one `classify` gives its whole text today, which each step
checks rather than reads off its fragments (2.4).

### 1.4 Where the text is read back

**The driver** reads the lowering's and the loader's text to place and name a refusal:

| What it reads | Where |
|---|---|
| the code: no text is read for it (step 24); a refusal's code is the one set where it was raised, `refused` when none was (`FALLBACK`) | `codes.rs:42` `assign` (called at `diag.rs:1002`, `:1291`, `mod.rs:873`) |
| the `expr` location marker `[expr-at A:O]` | `diag.rs:932`, `:1115`, `:1182` (`pdlang_front::expr::split_expr_at`, `expr.rs:100`) |
| the stage prefix `control: ` (dropped; a joined text split at each) | `diag.rs:774`, `:934`, `:1108`, `:1269` |
| the lines after the first, made notes | `diag.rs:1090`, `:1194` |
| `is driven by `` `X` ``: `unsupported-class` and its class | `diag.rs:940` |
| a flat patch's `connects to inlet N` and its two nodes: the `#X connect` record | `diag.rs:988`-`:1010` |
| the leading `` `X` (node N) ``: the box the refusal is placed at (when its class is the one named) | `diag.rs:937` (`node_numbers`, `:550`), `:1012`-`:1016`, `:1059`-`:1062`, `:363` `class_named` |
| a text ending `arg is not a number`: the note naming the argument (since step 25p the refusal's `ARG_NOT_A_NUMBER` `id`) | `diag.rs:1028`, `:1077` |
| a static refusal outside the static loadbang schedule that names no queue cause: ask the queue | `diag.rs:1114` `wants_queue_cause` (`OUTSIDE_STATIC`, `:1103`), called at `mod.rs:386` |
| the queue's cause joined to the static refusal, and the nodes of each part | `diag.rs:1184` (`QUEUE_REFUSES_IT`, `:1100`), `:1131`, `:1133` |
| every `node N` and its class, rewritten `object M` / made the user's box | `diag.rs:575` `node_refs`, `:714` `user_segment`, `:822` `user_objects`, `:376` `objects_for_places` |
| the `(inside `` `X` ``, node M)` notes of a library expansion | `diag.rs:641` |
| backticked names, to find the message box a send was made from | `diag.rs:739`, `:752` |
| an `unexposed-receive` warning's `receive '<name>'` (since step 25o the warning's `receive` field) | `diag.rs:1326` |
| the class of an `unsupported-class` / dropped unknown class, from `'...'` in the driver's own text (since step 25o the dropped class is carried beside its diagnostic) | `mod.rs:408`, `:1174` |
| `no connected inlet` / `no signal on inlet` (an artefact of an earlier neutralised box), `has no delread~ / vd~` and its `table `` `X` `` (since step 25n the table is the refusal's `table` field) | `mod.rs:427`, `:525`; `mod.rs:432`, `:437`, `:441` |
| the nodes a refusal names (artefact, and a `block~`'s cause) | `mod.rs:465`, `:522` |
| a loader refusal's `<file>:<line>:<col>: error: ` head | `mod.rs:880` |
| a `[r NAME WORD...]` refusal, for its help line | `help.rs:40` (`MULTI_ARG_BUS_REFUSAL`) |

**The layers** read their own refusals' text to choose what to do next: 26 sites (this list; read site by site from
`git grep -n -E 'Err\(\w+\) if |\b(e|e2|qe|te|le|cause|err)\.(contains|starts_with|ends_with|rfind|find)\(' -- crates/pdlang-control crates/pdlang-codegen crates/pdlang-front` with the test files and the files' inline test modules left out):

- codegen: `lower/delay.rs:2021`, `:2026` (the cascaded-delay retry), `lower/hv_order.rs:720` (an `internal` cause).
- control, the route choice in `control/plan.rs`: `:268`, `:330` and `:1120` (`LINE_TICKS_REFUSAL`), `:789`-`:801`
  (the queue's cause joined to the static refusal, `QUEUE_REFUSES_IT`), `:831`, `:889` (`vline~`), `:941`, `:954`,
  `:1019`, `:1044` (`TIMED_QUEUE_REFUSAL`), `:1082` (`C52_NEW`) and the predicates it calls, `plan.rs:2685`
  `queue_names_cause`, `params.rs:1869` `is_new_queue_refusal`, `timed.rs:179` `is_new_timed_refusal`, `msg.rs:735`
  `static_ls_artifact`.
- control, elsewhere: `qsim.rs:2534` (`QUEUE_FLAT_STMTS_REFUSAL`), `qsim.rs:2552` and `sim.rs:945` (a refusal of the
  box's own text, not inside an expansion), `sim.rs:2845` (`SENDS_BLOWUP`), `symvals.rs:2352` `send_loop_note`,
  `timed.rs:1755` (`TIMED_BOUND_REFUSAL`), and `warn.rs:248` `Warning::from_load_line` (a load warning named by its
  words, 1.5).
- front: `pdtree.rs:3326` (`HV_OBJ_RESTORE_MISSING_ARG`).

No stage rewrites a finished text into the pd modes' words (steps 23 and 23b): every raising site picks its words
by the mode (`refusal_text()`, or a `pd` flag its caller passes). The functions read by node alone, where the
patch's mode is not in scope (`control/msg.rs` `bus_name`, `params.rs` `qbus_name` and `extern_decl` with
`parse_pd_raw_args`), take the flag in their `*_in` form, which each caller that returns the refusal calls; the
mode-free form gives hvcc mode's words to the callers that drop the error.

### 1.5 Warnings

`git grep -n 'eprintln!\|eprint!' -- crates src ':!*_tests.rs' ':!*/tests.rs' ':!*/tests/*'` gives 43 lines, read
site by site: in the control and lowering layers one, `control/warn.rs:300`, the print of `warn::emit` itself when no
`warn::collect` runs; `midend.rs:1298` and `driver/soundfile.rs:546` are in inline test modules; the other 40 are
`crates/pdlang-driver/src/lib.rs`, the `render-emit-*` and `dev` commands printing their own output. `pdlex.rs:1544`
and `pdtree.rs:7157`, `:7160` (`println!`) are in test modules.

So every lowering warning is typed and returned already: `Warning` (`control/warn.rs:221`: a name of `docs/CLI.md`
"Warnings", a node, a text) is made where it is found and handed to `warn::emit` (36 lines in 14 control and codegen
files), and the driver's compile keeps them with `warn::collect` (`compile.rs:645`, `:715`); only the commands that run
without a collector print them, as their output. The five warnings the library printed itself at the first measurement
(`docs/ARCHITECTURE.md` 1.6) go through `emit` now. Left for O14: the front end's load warnings, `LoadInfo.warnings`
(a `Vec<String>` of `pdlang: warning: <file>:<l>:<c>: ...` lines), which `Warning::from_load_line` names by their
words (`warn.rs:248`).

### 1.6 The tests that pin error text

| What | Count | What it compares |
|---|---|---|
| release irdiff (`tests/tools/irdiff_mode.sh`), every corpus, probe and suite row, per mode | every comparison | IR, exit code and the whole stderr: the driver's diagnostics (kinds `drv`, `arm`) and the `render-emit-*` text (`GRAPH LOWERING FAILED: <text>`); a stderr change only in the class list of an `is driven by` text is counted `same-errlist`, not `differing` (the script's header, line 64) |
| the suite's `refused <text>` checks (`grep -c 'refused \$@' tests/cases/*.mk`) | 1,050 checks in 35 families, 1,654 rows | the first error holds `<text>` (`tests/README.md`); 611 of the checks are `vanilla.mk`'s (the first error's whole message), 204 `hvrefused.mk`'s |
| the suite's `warned <text>` checks | 96 checks in 17 families, 182 rows | as `refused`, for a warning |
| unit tests taking an error value (`git grep -h -E 'unwrap_err\(\)\|\.expect_err\(\|\.err\(\)\.unwrap\(\)' -- '*_tests.rs' '*/tests.rs'`) | 712 lines in 184 test files (control 124 files, codegen 53, driver 3, front 3, `src/` 1) | mostly `contains` of a fragment of the text |
| driver tests expecting an `error:` line (`git grep -c ': error: \|error: `' -- 'crates/pdlang-driver/*_tests.rs' 'crates/pdlang-driver/*/tests.rs'`) | 109 lines in 12 files | the printed diagnostic, whole or in part; `codes_tests.rs` also a sample text per rule (`each_rules_sample_refusal_is_named_by_its_code`) and the page against the codes |
| codegen fixtures holding raw texts | `crates/pdlang-codegen/testdata/pdenvthr/results.txt`, `pdsends/results.txt` | `GRAPH LOWERING FAILED: control: ...` lines |
| the sweep's expected hard errors (`expect=error` rows of `tests/corpus/corpus.txt`) | 0 rows (the one match is the format's comment, line 10) | |

The O14 row's check names "corpus-errors / sweep-err" rows: no file of the tree is named so any more (`git grep -n
'corpus-errors' harness ci` finds nothing; only older narrative in `docs/DESIGN-*.md`), and hvcc mode's expected
refusals are the suite's `refused` rows (`ci/README.md` "Expected hard errors"). `crates/pdlang-driver/src/driver/allerrs_tests.rs`
is not a listing of the texts: its 14 tests check that a compile reports every independent refusal, the error limit
and the closing count. The measurable form of "every error text identical" is therefore the release irdiff's stderr
compare (with `same-errlist=0`) and the full gate's suite rows; section 3 gives the commands.

## 2. The `Diag` type

### 2.1 Fields

```rust
/// crates/pdlang-front/src/diag.rs
pub struct Diag {
    pub severity: Severity,          // `pdlex::Severity`, moved here (pdlex re-exports it)
    pub code: Option<Code>,          // its docs/DIAGNOSTICS.md code; None: not set yet, the driver names the text
    pub id: Option<&'static str>,    // the message it is made from: its text constant's name (`TIMED_QUEUE_REFUSAL`)
    pub node: Option<usize>,         // the box the text is about: the `(node N)` it starts with
    pub class: Option<Box<str>>,     // the class the text names that node with (`` `X` (node N) ``)
    pub links: Option<Box<Links>>,   // the rarer placement fields, `Diag::edge()` / `Diag::inside()`:
                                     //   edge: Option<Edge>, a connection's two ends (src node, outlet, dst node, inlet)
                                     //   inside: Option<(usize, Box<str>)>, with `node` a node of a library expansion,
                                     //   the user's box it replaced, node and class (its `(inside `X`, node M)` note)
    pub expr_at: Option<expr::Loc>,  // an `expr` token (today's `[expr-at A:O]` marker)
    pub cause: Option<Box<Diag>>,    // the run-time queue's own refusal of a static refusal
    pub asks_queue: bool,            // a refusal of a box outside the static loadbang schedule: ask the queue's cause
    pub at: Option<Box<At>>,         // a lexer, tree or loader diagnostic's file and position (section 3 step 5)
    text: Box<str>,                  // today's text, exactly (a positioned one's: its message)
}

pub enum Code { MessageLoop, UndrivenSignalEdge, /* ... the 39 a raise sets */ UnsupportedClass, Refused }
impl Code {
    pub const ALL: &'static [Code];  // every code, `UnsupportedClass` and `Refused` last
    pub const fn name(self) -> &'static str { /* "message-loop", ..., "refused" */ }
}
```

`class` and `links` are boxed so that a `Diag` stays under 128 bytes (120 as built): clippy's `result_large_err`
fires at 128 on every `Result<_, Diag>`, and every function of the layers comes to return one (a unit test pins the
size). `edge` and `inside` share one box (`Links`) for that bound: each its own box made 128. `at_edge` sets
`edge`; `inside_of(M, X)` appends the `(inside `X`, node M)` note and sets `inside`, at the run-time queue's three
sites that name a library expansion's user box (`control/qsim.rs` `box_err` and the frame wrap, `control/sim.rs`'s
synthetic-node wrap); `inside_any()` is the innermost `inside` set on the refusal or a cause it joins (the last
note of its text). `Code` holds the 39 codes a raise sets, `UnsupportedClass` and `Refused` (`FALLBACK`); the driver's page test
(`codes_tests.rs`) reads `docs/DIAGNOSTICS.md` against `Code::ALL`'s names and the driver's own codes
(`DRIVER_CODES`), which are not in it. `unsupported-class` is the driver's for an `is driven by` text: the class
it names is the refusal's `class` with no `node` (`Diag::about_class`), placement as much as a code (no text is
read for it since step 25d).

The text is made where it is today, by the same `format!`, and kept whole: the stage prefix, the `[expr-at ...]`
marker, the queue's joined cause and every later line stay in it. The other fields say what the driver now reads back
from it (1.4). `id` is for the layers' own tests (1.4's 26 sites), which ask about one message, not about a code (a
code covers up to 186 sites); its value is the text constant's name, so it costs no new list.

### 2.2 Its home

A new module `crates/pdlang-front/src/diag.rs`, beside `compat.rs` (O17's base module, `docs/DESIGN-mode-rules.md` 5):
the front end is the crate every other one imports, and the loader raises refusals too (1.3: 7 codes have front-end
sites). `compat.rs` itself stays the mode table. `pdlex::Severity` moves into it and `pdlex` re-exports it, so its paths
stay; the lexer's own `pdlex::Diag` (a file position, no node) stays a separate type until the loader's step (step 5)
makes the loader's refusals `Diag`s with a file position, when the two can merge. The layering guard
(`tests/tools/check_layers.py`) scans `diag.rs` with the other front-end files: it imports no later layer.

### 2.3 Printed byte-identical

`Display` writes `text` as it is. The `render-emit-*` commands (`GRAPH LOWERING FAILED: {e}`,
`crates/pdlang-driver/src/lib.rs:707`), `dev route` (`route: refused: {e}`, `lib.rs:448`) and `dev queue-diag` print it
with `{}` as they print the `String` today; the driver's diagnostic is made from the same text with the same functions,
reading a field where it read the text. Nothing re-derives a text from fields, so no step can reword a message; what a
step can get wrong is a field that disagrees with its text, which the driver checks (2.4).

### 2.4 What replaces the fragment matching and the node finding

The driver takes a field when it is set and reads the text as today when it is not, and in a debug build (the one the
unit tests and the full gate's suite leg run, `ci/run.sh` `BIN=$CARGO_TARGET_DIR/debug/pdlang`) asserts that every set
field equals what the text reading gives: the leading `(node N)` and its class for `node` and `class`,
`split_expr_at` for `expr_at`, the `QUEUE_REFUSES_IT` split for `cause`. A step that sets a field at its sites is so
proven equal to today's reading by every unit test and every suite row in the pd modes and hvcc mode, not by review;
the release build reads the fields alone. The code is no longer read: step 24 deleted `RULES` and `classify`, after
step 24a's check that `classify` gave `refused` for every refusal raised with no code, so a refusal's code is the one
set where it is raised, `refused` (`FALLBACK`) when none is. When every site sets its placement fields, step 25 deletes
the other readers: `node_numbers` / `class_named` / `captures` as placement, `wants_queue_cause`, and the
`split_expr_at` call. `node_refs` / `user_objects` stay: they reword every `node N` of the text into the user's
`object M`, which is printing, not finding the node. `docs/DIAGNOSTICS.md`'s page test (`codes_tests.rs`) reads
`Code`'s list. Since step 25f a lowering refusal and its queue cause are placed from fields alone, and since step
25g a refusal's leading box of a library expansion is made the user's box from its fields (`inside`, `class`), since
step 25h the message box a send made from a `;` part is (`send_parts`), since step 25i a warning's boxes
(`Warning`'s `class` and `inside`), since step 25j the run-time queue refusal a `host-unreachable-receive`
warning quotes (`Warning::cause`), since step 25k the other boxes a `block~` / `switch~` refusal names
(`Diag::names`) and since step 25l a warning's class (`class_named` deleted) and the message boxes of the sends
made from a `;` part in the refusal it quotes; since step 25m the every-error listing reads no node number from a
later refusal's text (`node_numbers` deleted).

As built (step 1), the check is `field_mismatch` (`crates/pdlang-driver/src/driver/diag.rs`), run by `check_fields`
when `from_lowering_queue` starts, on the lowering's `Diag` and on the queue's own refusal; it panics with the field,
its value and the text's in a debug build and does nothing in a release one. Its readings (`code` is not checked
since step 24: no reading of the text gives it): `node` and `class` against the box the text's first line starts with (its `[expr-at ...]` marker
and stage prefix dropped), `` `C` (node N) `` or `C (node N)`, a backticked class read whole (`head_ref`, the box
`lowering_at` places a refusal at); `edge` against a flat patch's `connects to inlet` text, its source, destination
and inlet (`connects_to`; the outlet is not in the text); `expr_at` against `split_expr_at`; `cause` against the
text after the first `QUEUE_REFUSES_IT`, its own fields checked the same way; `severity` must be `Error`. `id` has
no reading of the text to agree with and is not checked. Each step that sets a field at its sites makes the driver
take it there. Since step 25d, which deletes the placement readings, the check compares only `expr_at`, `severity`
and a `cause`'s own fields; since step 25e, which deletes the driver's reading of the marker where `expr_at` is
unset, it also names a text that holds the marker with `expr_at` unset (the driver would print the marker); since
step 25f, an `inside` box the text holds no `(inside `X`, node M)` note of (`inside_notes`).

A code is set at its site by a builder, `Err(cerr(n, PD_TEXT_ARGS_REFUSAL).code(Code::BadArgument))`, `id` the same way
(`.id("PD_TEXT_ARGS_REFUSAL")`); `node` and `class` by the helpers of 1.2, which have them (`cerr`'s `n.index`,
`n.name`), so the 631 `cerr` calls and the other helpers' calls set them with no edit at the call.

What gives the code, as built (step 24): `codes::assign` takes the code set on the refusal the message is read from
(`message_code` for a queue join) and prints `refused` when none is set; no text is read. A set code reaches the
driver on each path: the loader's refusals (`mod.rs` `refusal`), the run-time queue's verdict (kept a `Diag`), a join
coded as its cause's code, else the static refusal's. An `is driven by` refusal is `unsupported-class` by its
`class` with no `node` (step 25c; its text reading deleted in step 25d).

### 2.5 Across `Result` boundaries, while other sites still return `String`

- `impl From<String> for Diag` and `From<&str>` (no fields set: the driver reads the text, as today), and
  `impl From<Diag> for String` (the text; its fields are dropped). So `?` works both ways: a function converted to
  `Result<_, Diag>` calls one still returning `String` and the reverse, and each file converts on its own.
- The helpers are generic over the caller's error type: `fn cerr<T: From<Diag>>(n: &Node, what: &str) -> T`, so
  `Err(cerr(n, w))` builds in a `String` function and a `Diag` one alike and its calls need no edit while files convert.
- `Err(format!(...))` becomes `Err(diag!(...))` (`diag!` is `Diag::from(format!(...))`), a token rewrite; `Err("...".into())`
  builds as it is.
- A wrapping `map_err(|e| format!("... {} ...", e))` (40 sites) becomes `map_err(|e| e.map_text(|t| format!(...)))`,
  which keeps the fields; a text that joins two refusals (`plan.rs:801`) sets `cause`.
- The layers' own tests of a text (1.4) read `e.text()` until their step asks `e.id`.
- `compile::Failure::Lower(Diag, LoadInfo)`, and the driver's `lowering_diagnostic` takes the `Diag`.

A field set at a site survives only on a path of `Diag` functions; where it meets a `String` function it is dropped
and the driver reads the text, so behaviour is today's either way. That is why the type switch (section 3 steps 1-5)
comes before the first family: after it every path from a site to the driver is a `Diag` path.

### 2.6 Warnings

`Warning` stays as it is: it is typed (name, node, text) and returned through `warn::collect` to every compile of the
driver (1.5), and the name is the warning's whole identity (`-W<name>`), so making it a `Diag` would add only fields it
never uses. O14's "warnings returned, not printed" is met except for the load warnings, which step 5 makes `Warning`s
in the loader, so `from_load_line` no longer names them by their words. The print in `warn::emit` stays: it is the
output of the commands that run without a collector.

### 2.7 Alternatives weighed

- **A side table** (each site records its code and node in a thread-local list, as `warn::collect` keeps warnings; the
  signatures stay `String`): no type switch. But the route choice raises refusals and drops them (`control/plan.rs`
  tries the static schedule, the timed path and the queue in turn), and the final text is often a join, a wrap or a
  rewrite (`QUEUE_REFUSES_IT`, the 40 `map_err` wraps, the pd modes' rewording of a finished text before steps 23 and
  23b moved it to the sites), so the driver would find its entry by the text's
  words again. Rejected.
- **A marker in the text**, as `[expr-at A:O]` is today: every printer of the text (`render-emit-*`, `dev route`, `dev
  queue-diag`, the harness tools that read them) must strip it, and the layers' own tests still read text. Rejected; the
  one marker there is becomes a field.
- **A message catalogue** (an id and its arguments, the text made when printed): the text would be re-derived at each
  of about 1,000 sites, the byte-identity risk at every one. Rejected for O14; it can be built later on this type, the
  `text` then made from `id` and its arguments one family at a time.
- **One type switch for the whole workspace**: 855 return types and every file new objects edit in one change.
  Rejected for size; the recommended switch is the same, in five changes (section 3), with the conversions of 2.5 at
  their seams.
- **An error crate** (`thiserror`, `anyhow`): a new dependency that gives neither the code nor the node. Not needed.
- **Recommended**: the text kept whole and the fields beside it (2.1), the type switched crate by crate with `From`
  conversions at the seams (2.5), then the fields set one family at a time under the driver's debug check (2.4).

## 3. Build order

**The check of every step.** The part-3 check (`docs/ARCHITECTURE.md` 3.1) holds, and of its parts these carry the
error text:

- A release `tests/tools/irdiff_mode.sh` in each of the three modes (hvcc, libpd, pdlang) against the step's base, with
  `differing=0` and `same-errlist=0` (irdiff takes a change in an `is driven by` text's class list as identical; a
  diagnostics step allows none): it compares every corpus, probe and suite row's IR, exit code and whole stderr, so
  every refusal text and every warning a row prints, on the driver kinds and the `render-emit-*` kinds. About 12 min a
  mode; the three run detached in parallel take about 45 min wall (`AGENTS.md` section 5).
- The full gate (`bash ci/gate.sh full`, about 11 min warm): its suite leg runs every row with the debug `pdlang`, so the
  driver's field check (2.4) runs on every refused row (1,050 `refused` checks over 1,654 rows, 96 `warned` over 182)
  and every compiling one, in each row's mode.
- `cargo test` (`bash ci/test.sh`, under a minute warm) with its count unchanged: the 712 lines of 1.6 that take an
  error value and the driver's 109, now also under the field check; `bash ci/test.sh driver` while a step edits the
  driver.
- For a step that edits the route choice (`control/plan.rs`: steps 4 and 22): `pdlang dev route` and `pdlang dev
  queue-diag --all` on every corpus row identical before and after, as O5 did (irdiff does not run them).

A step's own rows, before the gate: its codes' suite rows (the table of 1.3), with a debug build, through `make -C tests
check ROWS='<patterns>' PDLANG=<debug pdlang> GOLDEN_CACHE="$PDLANG_GOLDEN_CACHE"` (`AGENTS.md` section 5; these rows
only compile, so they need no golden render). The site counts below are 1.3's; "sites" for a type-switch step are its
files' `-> Result<_, String>` return types and their `Err(format!(` / `Err("` sites (1.1, 1.2).

**The type switch (no field set yet; the driver's reading unchanged).**

1. **`Diag` and the driver's boundary** (first step). `crates/pdlang-front/src/diag.rs` (new: `Diag`, `Code`, the
   conversions and `diag!`, `Severity` moved from `pdlex.rs` with its re-export), `crates/pdlang-front/src/lib.rs`,
   `expr.rs` (`From<ExprError> for Diag`, its `expr_at` set and its marker still in the text);
   `crates/pdlang-codegen/src/compile.rs` (`Failure::Lower(Diag, LoadInfo)`, and its builders' error type);
   `crates/pdlang-driver/src/lib.rs` (the commands print `{e}`), `driver/mod.rs` (`lowering_diagnostic`, `queue_refusal`),
   `driver/diag.rs` (`from_lowering_queue` takes the `Diag`; the field check of 2.4, with nothing set yet), `driver/codes.rs`.
   The codegen and control functions behind `compile.rs` still return `String`, converted at the seam; the step's
   sites are `compile.rs`' own and the driver's few callers.

   **Built.** What exists, file by file:
   - `crates/pdlang-front/src/diag.rs`: `Severity` (moved from `pdlex.rs`), `Code` with `ALL` and `name()`, `Edge`,
     `Diag` (2.1) with `error`, `text`, `into_text`, the builders `code` / `id`, `map_text`, `Display` (the text),
     `std::error::Error`, `From<String>`, `From<&str>`, `From<Diag> for String`, and the `diag!` macro; unit tests
     of the byte-identical `Display`, both conversions and `?` across them, `diag!`, `map_text` keeping every field,
     the builders, the codes' names, the size bound, `From<ExprError>`.
   - `crates/pdlang-front/src/lib.rs` declares it; `pdlex.rs` re-exports `Severity` (`pdlex::Severity` paths stay;
     the lexer's `pdlex::Diag` is unchanged); `expr.rs` has `From<ExprError> for Diag` (the rendered text, its
     marker kept, `expr_at` set). No path of this step carries an `ExprError` into a `Diag` yet: the conversion is
     used by its unit test only.
   - `crates/pdlang-codegen/src/compile.rs`: `Failure::Lower(Diag, LoadInfo)`; `plan_graph` returns
     `Result<GraphPlan, Diag>` (its `lower` callers convert with `?`); the embed / host-read refusals, the lowering
     and `-fhost-gui`'s error converted where they are wrapped. Its other `Result<_, String>` signatures (the object
     writers') are unchanged.
   - `crates/pdlang-driver/src/driver/mod.rs`: `lowering_diagnostic` takes `&Diag`, `queue_refusal` returns
     `Option<Diag>`; `more_refusals` and the artefact test read the text. `driver/diag.rs`: `from_lowering_queue`
     takes `&Diag` and `Option<&Diag>`, the test-only `from_lowering` `&Diag`; `field_mismatch` and `check_fields`
     (2.4). `crates/pdlang-driver/src/lib.rs` (`GRAPH LOWERING FAILED: {}`) and `driver/codes.rs` are unchanged:
     `Display` prints the text and `classify` still reads it.
   - Tests: the driver's `codes_tests.rs` (`Code::ALL` against `RULES` and `FALLBACK`), `queue_cause_tests.rs` (the
     field check passes on agreeing and unset fields, names each disagreeing one, and fires, in a debug build, through
     `from_lowering_queue` for the lowering's and the queue's `Diag`); the codegen and driver tests that took the
     `String` read `e.text()` / `e.into_text()`; `tests/tools/check_layers.py` and its self-test scan `diag.rs`.
   - Check: the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0`
     each; `cargo test` 4,222 passed (base 4,207, plus the 15 new tests).
2. **codegen**: every non-test file of `crates/pdlang-codegen/src/lower/` and `lower.rs`: 211 return types, 176
   `Err(format!(`, 2 `Err("`, 12 wrapping `map_err`s, the helpers `err` (`switch.rs`, `unit/region.rs`) and `refuse*`
   (`eval/tabsig.rs`) made generic. The two token rewrites (`Result<..., String>` to `Result<..., Diag>` in a
   signature, `Err(format!(` to `Err(diag!(`) are one transform script the change's instructions must allow
   (`docs/DESIGN-mode-rules.md` did its steps by hand; here they are about 390 identical edits), the rest by hand from the
   compiler's errors, with the 3 codegen text tests of 1.4 reading `e.text()`.

   **Built.** What exists:
   - Every non-test `Result<_, String>` of `lower.rs` and `lower/` (16 files) is `Result<_, Diag>`: 209 types
     (function return types, closure and `collect` types; 206 by the token rewrite, 3 by hand: two `[_; 2]` arrays
     and one return type split over lines), and `abi/hostgui.rs`' `Option<Result<HostOpts, Diag>>`. The 174
     `Err(format!(` sites are `Err(diag!(`; the 5 `.to_string()` / `format!` texts the compiler named take
     `.into()` / `diag!`. No `Result<_, String>` is left in the lowering.
   - The helpers `err` (`switch.rs`, `unit/region.rs`) and `refuse` / `refuse_hv` / `refuse_hvw` / `refuse_w`
     (`eval/tabsig.rs`) are generic, `fn err<T: From<Diag>>(..) -> T`; the 7 calls inside an `ok_or_else` / `map_err`
     closure, where `?` leaves the type open, name it (`refuse::<Diag>`). `resolve.rs`' depth refusal returns `Diag`.
   - The wraps: the two pd-mode rewordings of a `Diag` (`build.rs`' `front_end_passes`, `with_gui_host`; deleted by
     step 23b, the sites picking their words) and
     the four wraps of a lowering cause (`hv_order.rs`' `dac~` adds, `filters.rs`' inlet-1 signal, `sendrecv.rs`'
     two sub-patch orders) are `map_text`, which keeps the fields. A control function's `String` (the control plan,
     `table_defs`, `build_queue`, `ControlPlan::static_refusal`) converts at the call, by `?` or `From<String>`.
   - The layers' own readings of a codegen text (1.4: `delay.rs`' cascaded-delay retry, `hv_order.rs`' `internal`
     cause) read `e.text()`.
   - `compile.rs`: `HostGuiSource.error` and `host_gui_failed` carry a `Diag`; it converts only the control plan's
     `String` (`plan_graph`) and the sound file reads' (`embed_reads`, `host_reads`). `lower/signal.rs`'
     `route_diag` and `static_route_diag` return `Diag`, so the driver's `dev route` prints them through `Display`.
   - What stays `String`, and why: the object writers and the target setup (`compile.rs`' `emit_object*`,
     `write_object*`, `with_extrt`, `extrt_embed_refusal`; `lib.rs`' `emit_*_object*`; `midend.rs`), which are no
     lowering refusals; the texts the lowering keeps in its plans and reads later (`ReadKind::Error`, `FmaPlan`'s
     `errors`, the causes `undecided` stores), converted when they are returned; the warning texts; the
     `dev queue-diag --all` census (`queue_refusal_census`, a list of lines); and the driver's `queue_verdict`,
     which hands `dev queue-diag` and the public driver the queue's text (the run-time queue's refusals are the
     control layer's, step 3).
   - Tests: 79 codegen test files, `unit/ext.rs`' inline tests and `src/control_lowering_tests.rs` read the
     `Diag`: 200 lines read `e.text()` (`contains`, `starts_with`, `ends_with` and the whole-text compares, among
     them `fm6_tests.rs` `delay_texts_unchanged`, `fm7_tests.rs` and `delay/tabdel_hv_tests.rs`), 45 take
     `into_text()` (the helpers that return the text), and 42 helper or closure types are `Result<_, Diag>`; no
     test added or removed.
   - Check: the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0`
     each; `cargo test` count unchanged; clippy clean (`result_large_err` does not fire: `Diag` is under its bound,
     2.1).
3. **control, the run-time queue and the texts**: `control/qsim.rs` (113 return types, 193 raising sites),
   `text.rs` (73), `build_queue.rs` (39), `symvals.rs` (38), `poly.rs` (17), `ext_q.rs` (13), `bag.rs` (13),
   `queue_libs.rs` (5): 311 return types; and `cerr` (`msg.rs:171`) and the control helpers of 1.2 made generic. As
   step 2, by the same transform and the compiler.

   **Built.** What exists:
   - Every non-test `Result<_, String>` of the eight files is `Result<_, Diag>`: 315 types (function return types,
     closure and `collect` types; 314 by the token rewrite, 1 by hand: `build_queue.rs`' return type split over
     lines). The 11 `Err(format!(` sites are `Err(diag!(`, the `Err("` test fault `.into()`. No `Result<_, String>`
     is left in the eight files.
   - The helpers `cerr` (`msg.rs`), `ext_err` (`params.rs`), `pd_array_refusal` (`prims.rs`), `listbox_err`
     (`hostgui.rs`), `err` (`samplerate.rs`), `targets_refusal` (`build_queue.rs`) and `QSim::box_err` are generic,
     `fn cerr<T: From<Diag>>(..) -> T`, so the control files still returning `String` keep calling them. A call
     where the type is left open names it: `cerr::<Diag>` inside an `ok_or_else` / `map_err` closure before `?`,
     `cerr::<String>` where the text goes into a `Warning`, a `format!` or a `&str` argument.
   - The eight files' own error texts are made as `Diag`: `qsim.rs`' `loop_refusal`, `depth_refusal`, the node
     lookup and the `None` arms of its refusals, `build_queue.rs`' `stmts_refusal` and the shared plan's `internal`,
     `ext_q.rs`' `improper` and `empty_part`. A text of a step-4 file returned here (`bounds_loop_refusal`,
     `loop_analysis_refusal`, `ext_arm_refusal`, `bq_loop_cell_refusal`, `pd_creation_arg_refusal`,
     `bang_only_inputs`) takes `.into()`.
   - The layers' own readings (1.4): `send_plain_err` reads `e.text()` for the flat-statement test and the box
     prefix, and its `(inside ...)` wrap is `map_text`; `send_loop_note` takes and returns a `Diag`, its note added by
     `map_text`. `lower/signal.rs`' `queue_diag` rewrites the queue's refusal into Pd's words with `map_text`.
   - The seams to the files still returning `String` (step 4): a step-4 `QSim` method (`dollsym.rs`,
     `elseformat.rs`, `elsereceiver.rs`, `hostgui.rs`' listboxes, `makefilename.rs`, `samplerate.rs`, `vu.rs`) that
     ends in a call of a step-3 one returns `Ok(..?)`, and `qsim.rs`' calls of those methods do the same (about 40
     sites); `plan.rs` reads the queue's refusal through a local `build_queue` that returns its text, and the
     `dev queue-diag --all` census (`params.rs`) takes `Diag::into_text`. 11 step-4 files import `Diag` for these.
   - What stays `String`, and why: the warning texts; the texts the queue keeps in its plan and reads later
     (`QueuePlan::no_host_input`); and the `Option<String>` refusal checks other files read (`ext_q.rs`'
     `else_box_refusal`, `else_lb_refusal`, `else_sr_refusal`, `else_click_refusal`, `build_queue.rs`'
     `bq_loop_cell_refusal`), which take the `Diag` of a step-3 function by `into_text`.
   - Tests: 39 control test files and `lower/signal/signal_tests.rs` read the `Diag`: 76 lines read `e.text()`,
     10 take `into_text()`, 5 helper types are `Result<_, Diag>`, 4 test helpers convert the queue's `Diag` to the
     `String` of `check_lowered_classes_env` (`map_err(String::from)`); no test added or removed.
   - Check: the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0`
     each; `cargo test` count unchanged; clippy clean (`result_large_err` does not fire). No driver file changed.
4. **control, the static schedule and the rest**: `control/sim.rs` (62 return types, 127 raising sites), `plan.rs`
   (28), `ext.rs` (27), `prims.rs` (25), `timed.rs` (16), `msg.rs` (16), `oscpkt.rs` (14), `params.rs` (11) and the 20
   other control files with a `String` error: 292 return types; the 22 control text tests of 1.4 read `e.text()`.

   **Built.** What exists:
   - Every non-test `Result<_, String>` of the other 29 control files is `Result<_, Diag>`: 318 types (function
     return types, closure, field and `collect` types; 316 by the token rewrite, which matches the brackets over line
     ends, 2 by hand: `plan.rs`' `bmc_edges` and the wasm build's thread result, each split over lines). The 159
     `Err(format!(` sites are `Err(diag!(`; the texts the compiler named take `diag!` (a `format!` in an
     `ok_or_else` / `map_err` closure) or `.into()` (a `"...".to_string()`), and a cause read into a new text reads
     `e.text()` (52 sites). No `Result<_, String>` that carries an error is left in the control crate.
   - The control layer's own text helpers return `Diag`: `binop_mix_refusal` and `param_signal_refusal_with`
     (`params.rs`), `hash_refusal` (`prims.rs`), `pd_binop_arg_refusal` (`ops.rs`),
     `Sim::sim_depth_err` and `loop_analysis_refusal` (`sim.rs`), and the closures that make a file's texts
     (`ext.rs`' descriptor `refuse` and `malformed`, `classes.rs`' `lerr`, `oscpkt.rs`' `bug` and `past_end`,
     `samplerate.rs`' `shown`, `prims.rs`' `tref`, `sim.rs`' `list` and `until` texts). `HostLess::legacy`, the
     refusal a host-less receive's build keeps for later, is an `Option<Diag>`.
   - The route choice: `plan.rs`' `queue_fallback`, its pd-mode rewording and `pd_garray_method_err` take and return
     the `Diag`, their rewrites `map_text`, as do `classes.rs`' pd-mode rewording of a class refusal, `params.rs`'
     of a host parameter's extern declaration and `lower/signal.rs`' `route_diag` / `static_route_diag` words (the
     rewordings since deleted, steps 23 and 23b: the sites pick the pd modes' words, `params.rs` by
     `extern_decl_in`); the
     reads of a refusal's text (the class-level check, the queue's cause split, the fallback's box) read `e.text()`.
     `dev route` and `dev queue-diag --all` print every corpus row as before (`routes3`: 182 entries, both
     host-receive rules, the three modes).
   - The step-3 seams are gone: `plan.rs`' local `build_queue` (its callers take `super::build_queue`'s `Diag`), the
     40 `Ok(..?)` wraps of `dollsym.rs`, `elseformat.rs`, `elsereceiver.rs`, `hostgui.rs`, `makefilename.rs`,
     `samplerate.rs`, `vu.rs` and `qsim.rs`, and the `.into()` of the step-4 texts the queue returns:
     `loop_analysis_refusal` is a `Diag`, `bounds_loop_refusal`, `ext_arm_refusal`, `bq_loop_cell_refusal`,
     `pd_creation_arg_refusal` and `bang_only_inputs` an `Option<Diag>` (the test-only `*_loop_refusal` of
     `timed.rs`, `range.rs`, `rule_t.rs`, `t4.rs` and `pipebound.rs` too). `compile.rs` converts no control error:
     `plan_graph`, `embed_reads` and `host_reads` hand the lowering the control layer's `Diag`.
   - What stays `String`, and why: the warning texts (`plan.rs`' `-Wunsent-receive` parentheses and the queue cause
     they name, `binop_nan_text`); the texts kept and read later (`soundfiler.rs`' failed-open text, which the read
     posts; the rate factor's refusal `samplerate.rs` stores as the box's symbol argument; `QueuePlan::no_host_input`);
     the `dev queue-diag --all` census lines (`params.rs`' `queue_census`, `queue_refusal_census`); the `Option<String>`
     refusal checks other files read (`ext_q.rs`' `else_*_refusal`, `vline.rs`' `vline_shape_refusal`, `prims.rs`'
     `pd_array_shape_refusal`, whose box `plan.rs` names with `cerr`), which take a `Diag` by `into_text`; the
     driver's `queue_verdict`; and `ExtClass::load_ext_path`'s refusal, which the loader's `LoadError::Refused` takes
     as its text until step 5.
   - Tests: 147 test files of the control crate, 8 codegen test files, `driver/diag.rs`' two tests and
     `src/control_lowering_tests.rs` read the `Diag`: 608 lines read `e.text()` (`contains`, `starts_with`,
     `ends_with`), 47 asserts compare the first argument's `text()` with a text, 15 a `Result`'s
     `map_err(Diag::into_text)`, 47 helpers return `into_text()`, 94 helper or closure types are `Result<_, Diag>`;
     no test added or removed.
   - Check: the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0`
     each; `dev route` and `dev queue-diag --all` identical on every corpus row; `cargo test` count unchanged; clippy
     clean (`result_large_err` does not fire).
5. **The loader and its warnings**: `LoadError::Refused(Vec<Diag>)` with a file position (`pdtree.rs:976`); the driver's
   `refusal` / `loader_refusal` (`mod.rs:874`-`:905`) read the position instead of splitting `: error: `;
   `LoadInfo.warnings` made `Vec<Warning>` with their names set where they are found, `Warning::from_load_line`
   (`warn.rs:248`) deleted; the lexer's `pdlex::Diag` and the loader's file-positioned `Diag` merged.

   **Built.** What exists, file by file:
   - `crates/pdlang-front/src/diag.rs`: `Diag` has an `at: Option<Box<At>>` field, `At { file: Option<Box<str>>,
     pos: Pos }`, with `Diag::positioned(severity, pos, id, message)`, `in_file`, `pos()`, `file()` and `render(file)`
     (clang's `file:line:col: error: message`, `warning:` for a warning, the lexer's former `render`). A positioned
     `Diag`'s text is its message; `Display` and `From<Diag> for String` write it in clang's form, in its file (or
     `<input>`, as the lexer's `Display` did), and any other `Diag` as its text, as before. The text is a `Box<str>`,
     so that the boxed position keeps the `Diag` at 120 bytes (2.1's bound). `Warning` (name, node, text, `new`,
     `line`, its `Deref` and `Display`), `LINE_PREFIX`, the 31 warning names, `NAMES` and `is_name` moved here from
     `control/warn.rs`: the front end may not depend on the control crate (`tests/tools/check_layers.py`), and the
     loader names its warnings. `DOLLAR_ZERO_VALUE_TEXT` and `UNKNOWN_RECORD_TEXT`, which only `from_load_line`
     read, are gone.
   - `crates/pdlang-control/src/control/warn.rs` re-exports all of them (`control::Warning` and `warn::NAMES` paths
     stay) and keeps the sink: `collect`, `emit`, `printed`, `collecting`. `Warning::from_load_line` is deleted.
   - `crates/pdlang-front/src/pdlex.rs`: `pub use crate::diag::{Diag, Severity}`; its six diagnostics are
     `Diag::positioned`, their former `code` (`long-atom`, `unterminated-record`, ...) the `id` (H2: no
     `docs/DIAGNOSTICS.md` code; its readers compare it with a name, as they compare a text constant's), their
     `message` the text.
   - `crates/pdlang-front/src/pdtree.rs`: `LoadError::Refused(Vec<Diag>)`, `LoadInfo.hvcc_refusals: Vec<Diag>`,
     `Expander.errs: Vec<Diag>`; every producer places its `Diag` in its file with `in_file` where it called
     `render` (the expander's `err`, the hvcc IR box, a malformed abstraction's own errors, the unflattenable
     abstraction, hvcc mode's `#X connect` refusals), so the refusals of `places.rs` and of `load_patch_file_*` all
     carry the path, line and column. `LoadInfo.warnings: Vec<Warning>`, each named where it is made:
     `dropped-connection` (a bad `#X connect`), `repeated-connection`, `unknown-record`, `dollar-zero-value` and
     `clone-run-time-source` (a `clone` fed by a box other than a message box, at the clone box), its text the
     line's after `pdlang: warning: `, so `Warning::line` (and `Display`) prints the line it pushed.
     `refusal_lines` joins a refusal list as it prints (`-fhost-gui`'s box table reads it).
   - `crates/pdlang-codegen/src/compile.rs`: an `--ext-path` refusal is `LoadError::Refused(vec![e])`, the
     control layer's `Diag` whole; outside `warn::collect` the descriptor warnings join `info.warnings` as the
     `Warning`s they are, named `ext-descriptor-override`. `lower/abi/hostgui.rs` reads a refusal by
     `refusal_lines`.
   - `crates/pdlang-driver/src/driver/mod.rs`: `refusal` / `loader_refusal` take the `Diag` and place it from
     `file()` and `pos()` (an error with both), with no `: error: ` split; a refusal with no position (the
     `--ext-path` one, a descriptor's text) is the input file's, its printed text whole, as the split's fallback
     gave. `attempt` takes the load's `Warning`s as they are; `parse_failure` asks the lexer's
     `unterminated-record` by its `id`. `lib.rs` prints `{}` of the refusals and warnings as before;
     `driver/diag.rs` and `driver/codes.rs` are unchanged (`codes::assign` reads the `Diagnostic`'s message).
   - Names that `-W` sees: none differs. `from_load_line` gave each loader warning the name the loader now sets
     (its text tests matched exactly those four forms). The one place it could differ, an `--ext-path` override
     `from_load_line` named `dropped-connection`, never reached it: the public driver compiles under
     `warn::collect` (`compile::build_warned`), where those warnings are emitted, not pushed to `info.warnings`, and
     the `render-emit-*` commands print only the line.
   - What stays `String`, and why: `ParseError`'s reason (`LoadError::Parse`, a record number, placed by the
     driver's `parse_failure` from the tree); the `-fhost-gui` box table's error, the joined lines; the warning
     texts (a `Warning`'s text keeps its `<file>:<line>:<col>: ` prefix, the form `-W` and the render commands print).
   - Tests: 20 test files (15 `pdtree/*_tests.rs`, `pdtree.rs`' and `pdlex.rs`' own, `control/binsc_tests.rs`,
     `text_tests.rs`, `named_warnings_tests.rs`, `lower/build/pdtexts_tests.rs`): 24 reads of a refusal's text take
     its printed line (`to_string()`: 13 `contains` / `starts_with` / `rsplit`, 11 lists mapped before a `join` or a
     compare), 14 reads of the lexer's `code` take `id`, 7 of its position `pos().unwrap()`, and 9 helpers or
     asserts that compared a load warning with its printed line take `line()`;
     `load_lines_are_named_by_what_they_drop` loads a patch of each of its four warnings and checks the name the
     loader sets, in place of naming a line by its words; `diag.rs`' tests cover the position, its `Display`, its
     `String` and `map_text`. No test added or removed. `LoadError::Refused`: 34 uses in 21 files at the base, the
     same uses now (35 lines with `refusal_lines`' doc).
   - Check: the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0`
     each; `cargo test` 4,286 passed, as the base; `bash ci/test.sh driver` passes; `tests/tools/check_layers.py` and its
     self-test pass; clippy clean (`result_large_err` does not fire: `Diag` is 120 bytes).

**The codes, one family per step, smallest first.** Each step sets `code` at every site of its codes (the sites of 1.3,
the constant's uses where the text is a constant) and nothing else; the driver's field check proves each one. A family
is one code, or the small codes of one `docs/DIAGNOSTICS.md` section together.

| Step | Family (codes) | Sites | Files (lines' crates) | Suite checks (rows) |
|---|---|---|---|---|
| 6 | signal objects, small: `reblock`, `undriven-signal-edge`, `mixed-inlet`, `signal-bus`, `runtime-value` | 34 | `lower/unit/region.rs`, `lower/filters.rs`, `lower/resolve.rs`, `lower/sendrecv.rs`, `lower/plans.rs`, `control.rs`, `control/params.rs`, `control/timed.rs`, `control/plan.rs`, the driver's `diag.rs` and `codes.rs` | 31 (46) |
| 7 | `hvcc-graph` | 35 | `lower/build.rs`, `filters.rs`, `hv_order.rs`, `plans.rs`, `resolve.rs`, `control/classes.rs`, `control/plan.rs`, `control/timed.rs` | 22 (22) |
| 8 | reading and checking, small: `unsupported-class`, `hvcc-ir-object`, `outside-scope`, `hvcc-unknown-class`, `ext-descriptor`, `toplevel-lets`, `old-dial`, `no-output`, `io-channel`, `signal-into-control`, `bad-connection` | 39 | `lower/resolve.rs`, `lower/build.rs`, `lower/signal.rs`, `control/classes.rs`, `control/desugar.rs`, `control/ext.rs`, `control/msg.rs`, `control/params.rs`, `control/plan.rs`, `control/build_queue.rs`, `control/ext_q.rs`, `pdtree.rs`, the front end's `diag.rs` (`Code::UnsupportedClass`), the driver's `diag.rs` and `codes.rs` | 252 (348) |
| 9 | delay lines and messages into signal objects: `delay-line`, `message-into-signal` | 45 | `lower/delay.rs`, `lower/sendrecv.rs`, `lower/resolve.rs`, `lower/unit/ext.rs`, `control/msg.rs`, `control/plan.rs`, `control/qsim.rs`, `control/build_queue.rs` (a constant raised in `qsim.rs`), `control/classes.rs` | 50 (65) |
| 10 | tables and files: `garray-method`, `soundfiler`, `table-access` | 55 | `lower/eval/tabsig.rs`, `lower/build.rs`, `control/prims.rs`, `control/qsim.rs`, `control/sim.rs`, `control/soundfiler.rs`, `control/build_queue.rs`, `control/plan.rs` (`control/msg.rs`' two constants raised there) | 23 (36) |
| 11 | arguments and messages, small: `external-method`, `list-function`, `time-unit`, `no-table-name`, `runtime-symbol`, `host-parameter` | 63 | `lower/unit/ext.rs`, `lower/delay.rs`, `control/ext_q.rs`, `expand.rs`, `msg.rs`, `plan.rs`, `prims.rs`, `qsim.rs`, `sim.rs`, `text.rs`, `symvals.rs`, `hvinit.rs`, `params.rs`, `classes.rs` (`control/host.rs`' constants raised in `qsim.rs`) | 70 (111) |
| 12 | control, small: `control-source`, `control-target`, `message-loop`, `queue-class` | 63 | `control/plan.rs`, `sim.rs`, `qsim.rs` (`control/host.rs`' and `symvals.rs`' constants raised in `qsim.rs`) | 186 (399) |
| 13 | `class-not-lowered` | 65 | `control/classes.rs`, `hostgui.rs`, `plan.rs`, `qsim.rs` (`control/host.rs`' texts raised there), `pdtree.rs` | 25 (37) |
| 14 | `hvcc-undefined` | 66 | `control/ops.rs`, `prims.rs`, `sim.rs`, `qsim.rs`, `timed.rs`, `build_queue.rs`, `makefilename.rs` (`control/host.rs`' and `timed.rs`' constants raised in `qsim.rs`, `sim.rs` and `build_queue.rs`); `expr/cfold.rs` with step 15 (`expr.rs`' `ExprError`, `control/ctlexpr.rs`) | 28 (30) |
| 15 | sends and symbols: `send-receive`, `symbol-value` | 73 | `control/classes.rs`, `hvinit.rs`, `msg.rs`, `plan.rs`, `qsim.rs`, `sim.rs`, `expand.rs`, `prims.rs`, `text.rs` (`control/host.rs`', `msg.rs`', `timed.rs`' and `hvinit.rs`' constants raised there); `build_queue.rs`' `order_init` raise left to a change of that file | 31 (34) |
| 16 | `hvcc-port` | 83 | 22 files (15 control, 6 `lower/`, `pdtree.rs`) | 30 (31) |
| 17 | `static-schedule` | 85 | `control/build_queue.rs`, `ctlexpr.rs`, `fudi.rs`, `msg.rs`, `oscpkt.rs`, `plan.rs`, `sim.rs`, `timed.rs` | 43 (55) |
| 18 | `no-method` | 103 | 14 files (11 control, `lower/sigexpr.rs`, `expr/boxes.rs`, `pdtree.rs`) | 15 (30) |
| 19 | `bad-argument`, codegen and front end | its share of 186 (37 of the 134 text lines) | `lower/build.rs`, `delay.rs`, `filters.rs`, `resolve.rs`, `unit/region.rs`, `expr.rs`, `expr/pdfold.rs`, `expr/boxes.rs` | 111 (159), with step 20 |
| 20 | `bad-argument`, control | the rest (93 text lines) | 21 control files: `control/prims.rs`, `msg.rs`, `text.rs`, `expand.rs`, `build_queue.rs`, `dollsym.rs`, `plan.rs`, `timed.rs`, `ext.rs`, `ext_q.rs`, `qsim.rs`, `fudi.rs`, `oscpkt.rs`, `params.rs`, `queue_libs.rs`, `classes.rs`, `ops.rs`, `soundfiler.rs`, `makefilename.rs`, `sim.rs`, `symvals.rs` | as step 19 |

**Step 6, built.** Every site of its five codes sets `code`, by the builder at the refusal (`cerr::<Diag>(n, X).code(..)`,
`err::<Diag>(b, ..).code(..)`, `diag!(..).code(..)`), file by file:
- `lower/unit/region.rs`: `reblock` at its two `BLOCK_REBLOCK_REFUSAL` refusals (a `block~` region's `inlet~` /
  `outlet~` outside it, a signal object on a reblocked canvas). `lower/switch.rs` only defines the constant and is
  unchanged.
- `lower/filters.rs` (a signal into the right inlet of a scalar-argument binop) and `lower/resolve.rs` (a signal and a
  message on `osc~`'s frequency inlet): `mixed-inlet`.
- `lower/sendrecv.rs`: `signal-bus` at its four `Err(diag!(..))` refusals (no name, arguments other than one name, a
  connected inlet past a signal send's first, more than one `s~` for a sub-patch's `r~`) and its five
  `ReadKind::Error` texts of a bus read (a `catch~` or `r~` with no sender, twice, and an `r~` with more than two). A
  read error is kept in the plan and returned when the `r~` is reached, so `ReadKind::Error` carries a `Diag`
  (`lower/plans.rs`), its two reads in `resolve.rs` return it as it is, and its other texts (a delay-line reach, the
  two unverified two-send orders, the pd modes' undecided sort order) are `diag!` with no code; three test matches read
  `e.text()`.
- `control/params.rs`: `mixed-inlet` at `binop_mix_refusal`'s two last texts (`MIXED_INLET_REFUSAL_PD`,
  `MIXED_INLET_REFUSAL`); its flat sub-patch and `pd @hv_obj` texts name another cause and stay unset.
  `param_coupling_failures` is made from `coupling_failures`, the same texts as `Diag`s, an undriven control edge's
  (`CTL_EDGE_UNDRIVEN`) with `undriven-signal-edge`, the signal-to-control edge's and the missing node's with none;
  `first_coupling_failure` is the first of them (or the `(no failing coupling found)` text), and
  `param_signal_refusal_with` takes the cause as a `Diag` and joins it with its code (`coded_as`).
  `param_coupling_failures`' lines (`queue_census`, `dev queue-diag --all`) are as before.
- `control/timed.rs`: `runtime-value` at its three refusals of a `snapshot~` or `timer` output that reaches anything
  but `print` (`SIGCTL_SNAP_OUT_REFUSAL` twice, `TIMED_TIMER_OUT`); `control/plan.rs` at its three of a `threshold~`
  output (`SIGCTL_THR_OUT_REFUSAL`, one closure).
- `control/plan.rs`, the joins: a refusal that joins a cause takes the cause's code, from the `Diag` that made it,
  never by its text: the host-parameter coupling refusal (the first coupling, or the class check's / queue's refusal,
  through `param_signal_refusal_with`), the `vcf~` q refusal's `does not take this patch` (a MIDI text with no code,
  `binop_mix_refusal`, or the first coupling) and `midi_signal_plan`'s `refuse` (the first coupling, or the class
  check's / queue's refusal). The `vcf~` q join is not split at `QUEUE_REFUSES_IT`, so `classify` reads its whole
  text: it holds no earlier rule's fragment, and its code is the cause's.
- `control.rs`: re-exports `coded_as` and `first_coupling_failure`; `param_coupling_failures` only for the tests.
- The driver: `from_lowering_queue` takes the code of the refusal the error's message is read from, the queue's
  refusal when `queue_at` placed the queue's cause (and the lowering's text joins none of its own), else the
  lowering's (`message_code`), through `codes::assign_set`: a set code where `assign` would classify the message,
  `assign` when none is set. In a debug build `assign_set` panics when `classify` reads the message (the first line,
  its nodes the user's objects) as another code, so a code its text gives only past the first line, which the field
  check (reading the whole text) passes, stops the suite instead of printing another code.

Left unset: none of the sites listed. No text of the five codes holds an earlier rule's fragment (the field check and
`assign_set`'s check over `cargo test` and the 31 checks' rows). The joins of a static refusal and the queue's cause
that are not this family's (`plan.rs`' `QUEUE_REFUSES_IT` joins of a timed or static refusal and `build_queue`'s
text) make their text anew and set no code: their causes are later steps' codes.

Check: the 31 checks' rows (62 rows by their patterns) with the debug build, 72 checks passed; the release irdiff base
vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,291 passed (base
4,289, plus the two driver tests: a set code taken from the queue's refusal or the lowering's, and the debug check
firing on a code the message reads otherwise).

**Step 7, built.** Every site of `hvcc-graph` sets `code` by the builder at the refusal, file by file:
- `lower/build.rs`: `bgm_sc_input`'s fan-in into a signal-to-control object's inlet 0 that holds a `*~ 0` source.
- `lower/filters.rs`: `rmstodb~`'s zero-buffer input (no signal into inlet 0). Its inlet-1 join (`has no scalar arg
  and no signal on inlet 1:`) is `map_text`, which keeps its cause's code: no site.
- `lower/hv_order.rs`: the three `whether hvcc keeps` texts (`HvGraphs::before`, `var_read_first`, `var_reach`),
  and the `dac~` order join: `hv_dac_order` sets the code after `map_text`, over its cause's. The causes it joins
  (`before`'s `internal` texts, its outlet, same-leaf and no-leaf texts, the `whether hvcc keeps` one, and the
  repeated-channel Python-set text) hold no earlier rule's fragment, so the joined text reads as this code whatever
  the cause. The other joins of these texts (`sendrecv.rs`' two signal-bus order texts, `hv_snap_order`, the delay
  order, `eval/tabsig.rs`' table reader) keep the cause's code or make a new text, as before.
- `lower/plans.rs`: `FmaPlan`'s unverified-shape texts are kept as `Diag`s (`errors: HashMap<usize, Diag>`), returned
  as they are when the `*~` is lowered: the `*~ 0` and the dead-object texts set the code where they are made.
- `lower/resolve.rs`: the `*~ 0` fan-in, the deleted `*~`, the unconnected inlets of `cpole~` / `czero~` / `czero_rev~` and of `vcf~`,
  and the cyclone abstraction's zero buffer.
- `control/classes.rs`: `check_sig_subpatch`'s two silent sub-patch texts (`SIGSUB_ZERO_REFUSAL`,
  `SIGSUB_EMPTY_OUTLET_REFUSAL`, by `lerr`) and the hvcc-mode order-dependent class inside a signal sub-patch.
- `control/plan.rs`: the message into a kept sub-patch `inlet~` (`SIGCTL_LET_ORDER_REFUSAL` /
  `SIGCTL_LET_ORDER_REFUSAL_PD`), the library loadbang tie (`LIB_LOADBANG_TIE_REFUSAL`) and the several
  `snapshot~` / `threshold~` order (`SIGCTL_MANY_REFUSAL` / `SIGCTL_MANY_REFUSAL_PD`); `control/timed.rs` only
  defines the constants and is unchanged, as is `control.rs`' re-export of them.

Left unset: `plans.rs`' fan-in re-route text (`through the identity node N reduced ...`). Its fragment, `through the
identity object`, is there only once the driver words `node N` as the user's `object M`, so the field check, which
reads the text as made, reads `refused`; the driver's code for it (`hvcc-graph`) comes from the message, as before.
No other text, in either mode's words, holds an earlier rule's fragment.

Check: the 22 checks' rows with the debug build, 22 passed, and the `build.rs` site's text reached by a probe (a
`snapshot~` fed by an `osc~` and a `*~ 0`, hvcc mode) printed with the code, the field check passing; the release
irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,295
passed, as the base.

**Step 8, built.** Every site of the reading and checking family sets `code` by the builder at the refusal, file by
file:
- `crates/pdlang-front/src/diag.rs`: `Code::UnsupportedClass` (`unsupported-class`), after the rules' codes and before
  `Refused` in `Code::ALL`. The driver reads that code from a lowering text whose first line names the class driving a
  signal inlet (`is driven by `X``, `diag.rs` `driven_by`, shared by `lowering_at` and the field check), not by
  `RULES`, so `field_mismatch` reads it the same way before `classify`; `codes_tests.rs` compares `Code::ALL`'s names
  with `RULES`' codes, then `codes::UNSUPPORTED_CLASS`, then `FALLBACK`. `assign_set` takes no part: `lowering_at`
  makes that diagnostic with its code, not a generic one.
- `lower/resolve.rs`: `unsupported-class` at `resolve_edge`'s last arm (a source class the walk cannot lower).
- `lower/build.rs`: `bad-connection` at the two `dac~` texts of an edge past its inlets; `io-channel` at the `dac~`
  channel argument that is not an integer and the channel outside 1..2; `no-output` at the two `dac~` texts with no
  connected inlet; `signal-into-control` at the signal fan-in into a signal-to-control object.
- `lower/signal.rs`: `io-channel` at `adc_channels_mode`'s four texts (`-m`, a channel outside 1..64 in either mode, an
  argument that is not an integer). Three tests of `signal/signal_tests.rs` compare the whole `Diag` and expect the code.
- `control/classes.rs`: `toplevel-lets` at `check_hvcc_rejects`' top-level `inlet~` / `outlet~` (its pd-mode
  rewording, `on the top-level patch is not lowered by pdlang`, reads as the same code); `old-dial` at
  `check_node_class`'s `hdl` / `vdl` (`HDL_VDL_REFUSAL`); `hvcc-unknown-class` at its `ERROR_UNKNOWN_OBJECT` text in
  hvcc mode only.
- `control/msg.rs`: `class_reason_refusal`, the refusal of a box for its class-level reason (`refused_reason`), sets
  `signal-into-control` for `STATIC_SIGNAL_READ` and `old-dial` for `HDL_VDL_REFUSAL`; `control/plan.rs`'s class check
  raises it. The receive's refusal kept for later (`bmc_recv_refusal`) is a run-time input's, with no code.
- `control/plan.rs`: `bad-connection` at the hvcc-mode control self-connection; `signal-into-control` at
  `SIGCTL_INLET_REFUSAL` (the constant in `control/timed.rs` unchanged, as is `control.rs`' re-export) and at the
  signal edge into a control object. `control/build_queue.rs` (the queue's self-connection), `control/desugar.rs`
  (`self_connection_check`) and `control/ext_q.rs` (a message past a C external's inlets): `bad-connection`.
  `control/params.rs`: `signal-into-control` at the coupling failure of a signal-to-control edge, which the host
  parameter join keeps (`coded_as`).
- `control/ext.rs`: `ext-descriptor` at the `--ext-path` directory that is not one and the one that cannot be listed.
  They reach the driver as a loader refusal (`compile.rs`' `LoadError::Refused`, the driver's own `--ext-path` load in
  `lib.rs`), so the code is set but not yet read.
- `pdtree.rs`: `hvcc-ir-object` at the `pd @hv_obj` box in hvcc mode, `bad-connection` at hvcc mode's refused `#X
  connect`. A loader refusal is printed by `driver/mod.rs` `refusal` through `codes::assign`, which reads the text,
  and no field check reads it: these codes are set but not yet checked or read (step 22's `id` reading reaches the
  loader's path).

Left unset: in the pd modes, `check_node_class`'s `ERROR_UNKNOWN_OBJECT` text and the `pd @hv_obj` box. The first was
reworded after the refusal into what Pd does with the class, which reads as `outside-scope` or `class-not-lowered`
(the class check picks those words itself since step 23, `pdtree::pd_class_text`); the second's own words (`PD_HV_IR_OBJECT_REFUSAL`) read as
`class-not-lowered`. The pd modes give that refusal only for a box whose canvas holds no box, nothing or comments only
(to Pd an empty sub-patch); one that holds a box is compiled as Pd's sub-patch named `@hv_obj`, with the
`hv-obj-subpatch` warning (docs/CLI.md "Warnings"). `outside-scope` has no site of its own: its texts are the class
check's pd-mode words of an excluded or a deferred class (`pd_class_text`), which the class check codes since step
24a. `pdtree.rs`' other fragments of the family (the `ERROR_UNKNOWN_OBJECT` and top-level let patterns the pd-mode
rewording matched,
the repeated `#X connect`, a warning's text) and the driver's own texts (`lib.rs`' `--ext-path` print,
`driver/mod.rs`' signal-into-control diagnostic, `driver/diag.rs`' reading of a flat patch's `connects to inlet`)
raise no `Diag`. No set text, in either mode's words, holds an earlier rule's fragment.

Check: the 339 rows whose `refused` check names one of the codes, with the debug build, 339 passed; the release
irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,310
passed (base 4,309, plus the driver test that an `is driven by` text reads as `unsupported-class`).

**Step 9, built.** Every site of `delay-line` and `message-into-signal` sets `code` by the builder at the refusal, a
constant at each raising use, file by file:
- `lower/delay.rs`: `delay-line` at the 17 delay-line texts: a `$` in a table name (`vd_name`, `delay_args`), the delay
  time that is not a number (`delay_args`, `delread_args_pd`), missing, past the two arguments or not positive and
  finite; the two `delwrite~` of one name; a `delread~` or `vd~` that no `delwrite~` writes (the first made in an
  `ok_or_else`, now a `diag!`), a `delread~` longer than its line, its incoming edge (`has an incoming edge` is also
  `message-into-signal`'s fragment: `delay-line`'s rule reads first); a `delwrite~` no reader reads; the two `vd~`
  whose delay time depends on a delay-line read; and the signal send's input chain in a patch with cascaded delay
  lines, whose joined `CASCADE_SEND_READ_CAUSE` holds no earlier rule's fragment.
- `lower/sendrecv.rs`: `delay-line` at the `$` in a signal send's or receive's name, `message-into-signal` at the edge
  into an `r~` (its `catch~` twin reads as `hvcc-port`, a later step).
- `lower/resolve.rs`: `message-into-signal` at the connected inlets of `osc~` (`only a constant osc~`), `sig~`,
  `noise~`, `clip~`, `lop~`, `hip~`, `bp~` and `vcf~`'s q inlet.
- `control/msg.rs`: `delay-line` at `del_arg_ms`' delay time that is not a number.
- `control/plan.rs`: `delay-line` at `delwrite~`'s `clear` (`PD_DELWRITE_CLEAR_REFUSAL`); `message-into-signal` at
  the message into a signal-rate `phasor~`'s frequency inlet, the signal edge into `line~`, the message into a
  signal-only object, and `tabw_queue_plan`'s refusal when its text is `PD_SIGOBJ_COUPLING_REFUSAL` (the other texts it
  chooses, a table's, a `value`'s, are other codes').
- `control/qsim.rs`: `message-into-signal` at the float into `tabwrite~`'s signal inlet (`PD_TABW_FLOAT_REFUSAL`, its
  constant in `control/build_queue.rs` unchanged) and the message into a signal table reader
  (`PD_SIGOBJ_COUPLING_REFUSAL`).
- `control/classes.rs`: `message-into-signal` at `check_sig_subpatch`'s message through a signal sub-patch's `inlet~` /
  `outlet~` (`SIGSUB_MESSAGE_REFUSAL`, by `lerr`).

- `lower/unit/ext.rs`: `message-into-signal` at the message edge into a C external's signal-only inlet.

`control.rs`' re-exports of the constants and the driver are unchanged. Left unset: none of the sites listed. No set
text, in either mode's words, holds an earlier rule's fragment.

Check: the 65 rows whose `refused` check names one of the two codes, with the debug build, 65 passed; the release
irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,310
passed, as the base.

**Step 10, built.** Every site of `garray-method`, `soundfiler` and `table-access` sets `code` by the builder at the
refusal, a constant or a text builder coded at each raising use, file by file:
- `control/qsim.rs` and `control/sim.rs`: `garray-method` at the refusals of a `garray` method into a table something
  reads, made by `prims.rs`' `pd_garray_refusal_of`, `pd_normalize_arg_refusal` and `pd_garray_method_refusal` (the
  queue's three, the static schedule's two); `soundfiler` at the run-time `soundfiler read` (`SF_RUNTIME_REFUSAL`,
  one each) and the queue's host-loaded one (`SF_HOST_RUNTIME_REFUSAL`). `qsim.rs` sets `table-access` at the `set`
  naming another table into the queue's `tabread` (`QUEUE_TABSET_REFUSAL`), the `set` into an hvcc-mode `tabwrite~`
  (`HV_TABW_SET_REFUSAL`, its constant in `build_queue.rs`) and the `set` naming no table into a reader.
- `control/soundfiler.rs`: `soundfiler` at its four run-time read refusals (the read no load cascade sends, the
  embedded and the host-loaded read a run-time box may reach, with or without that box's name); `table-access` at the
  `read` into a name that is no table of the patch.
- `lower/eval/tabsig.rs`: `table-access` in its four refusal helpers (`refuse`, `refuse_hv`, `refuse_hvw`,
  `refuse_w`), whose every text starts with the reader's or writer's prefix (`TABSIG_REFUSAL`, `TABRECV_REFUSAL`,
  `TABSEND_REFUSAL`, `HV_TABOSC_REFUSAL`, the control layer's `HV_TABREAD_REFUSAL`, `HV_TABW_REFUSAL`,
  `TABW_REFUSAL`); each of the file's refusals of the family is a call of one of them. No reason a helper is given,
  nor the `hv_order.rs` cause one of them joins, holds an earlier rule's fragment.
- `control/build_queue.rs`: `table-access` at the hvcc-mode control `tabwrite` refusals (`HV_TABWRITE_Q_REFUSAL`,
  one closure).
- `control/prims.rs`: `table-access` at the second hvcc table of one name, the second writer of a table written at
  run time, the reader of a name no table has and the `set` naming no table; `array define`'s pointer outlet
  (`PD_ARRAY_POINTER_REFUSAL`) where `pd_array_specs_rt` makes it. Its joins keep the code (`coded_as`): the box's
  shape refusal, which `pd_array_shape_refusal` now returns as the `Diag` and `control/plan.rs` joins, and the
  `pd_array_specs` / `pd_array_spec` wraps of `prims.rs`, `qsim.rs` and `build_queue.rs`.
- `control/plan.rs`: `table-access` at the hvcc-mode signal reader of a table a control box writes
  (`HV_TABREAD_REFUSAL` / `HV_TABOSC_REFUSAL`, `control/msg.rs`' constants, which only that site raises).

Left unset: `lower/build.rs`' hvcc-mode `tabwrite~` whose input reads a table whose writer also runs before its
readers, until that file's next change sets it (its text reads as the code today, so the field check passes on the
unset field); `symvals.rs`' wrap of `pd_array_specs_rt`, which makes a new `Diag` and drops the pointer refusal's
code (its text read as today). No set text, in either mode's words, holds an earlier rule's fragment.

Check: the 36 rows whose `refused` check names one of the three codes (no row names `garray-method`), with the debug
build, 36 passed; the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0`
each; `cargo test` 4,311 passed, as the base.

**Step 11, built.** Every site of `external-method`, `list-function`, `time-unit`, `no-table-name`, `runtime-symbol`
and `host-parameter` sets `code` by the builder at the refusal, a constant at each raising use, file by file:
- `control/ext_q.rs`: `external-method` at the float into a C external's main signal inlet beside a signal
  connection (`PD_EXT_UNIT_FLOAT_REFUSAL`).
- `control/expand.rs`: `list-function` at `list`'s three texts (creation args after the sub-selector, a case
  variant of a list type, a type `__list` lacks). The pd modes' words of the case variant (`list_case_refusal`, picked
  at the site since step 23) name no rule, so `expansion_mode` raises it in those modes uncoded (`list_case_refusal`, shared with
  hvcc mode's coded one); the other two keep a fragment in either mode's words.
- `control/msg.rs` (`del_arg_ms`' arguments past the time) and `control/plan.rs` (`check_pd_clock_units`' `tempo`
  message box, `pd_creation_unit`'s time unit that is not a symbol and its sample unit, `PD_CLOCK_UNIT_REFUSAL`):
  `time-unit`. The bound proofs' `a clock with a creation time unit is not proven` (`control/pipebound.rs`,
  `rule_t.rs`, `t4.rs`) is a proof's failure its caller drops (`.ok()`), never a refusal: no site.
- `lower/delay.rs` (`vd_name`'s and `delay_args`' missing name), `control/plan.rs` (hvcc mode's `tabread` /
  `tabwrite` with no argument), `control/prims.rs` (`pd_array_args`' missing name, `pd_mtab_init`'s `tabwrite` with
  no name or another argument) and `control/qsim.rs` (the queue's table reader with no name): `no-table-name`.
- `control/text.rs`: `no-table-name` at the three nameless `text` boxes (`PD_TEXT_NO_NAME_REFUSAL`,
  `PD_TEXT_CLIENT_NO_NAME_REFUSAL`, `PD_TEXT_FROMLIST_REFUSAL`) and at the `text fromlist` list
  `tx_define_write` refuses (`PD_TEXT_FROMLIST_REFUSAL`, its first fragment `no-table-name`'s). `text_box` returns a
  `Diag` (the text alone), as does `pd_text_shape_refusal`, so the box's refusal (`pd_text_q`) and the static
  route's (`plan.rs`) join it with its code (`coded_as`); `tx_define_write` takes its refusal as a `Diag`.
- `control/qsim.rs`, `control/sim.rs` and `control/symvals.rs`: `runtime-symbol` at the queue's `list fromsymbol` /
  `tosymbol` (`PD_LIST_SYM_QUEUE_REFUSAL`), a run-time selector into `sel` (`PD_SEL_ANY_REFUSAL`), into a `trigger`
  (`PD_TRIGGER_ANY_REFUSAL`, queue and static schedule), into a `symbolatom` (`PD_SYMATOM_RTSEL_REFUSAL`:
  `pd_symatom_in` returns a `Diag`, joined with its code), into a one-argument `sel` (`PD_SEL1_MSG_REFUSAL`) and into
  a one-argument `route`'s right inlet (`PD_ROUTE1_MSG_REFUSAL`, `PD_ROUTE1_SYM_MSG_REFUSAL`).
- `control/qsim.rs` (the extern MIDI output and parameter sends' shapes, `HOST_SEND_SHAPE_REFUSAL`,
  `HOST_SEND_ANY_SHAPE_REFUSAL`, `PARAM_SEND_SHAPE_REFUSAL`, and in the pd modes `HOST_SEND_SHAPE_REFUSAL_PD` /
  `PARAM_SEND_SHAPE_REFUSAL_PD`, picked at the raise; `control/host.rs` and `params.rs` define them),
  `control/hvinit.rs` (`HV_INIT_EXTERN_REFUSAL`) and `control/params.rs` (`ext_err`'s `PARAM_SHAPE_REFUSAL` texts,
  the default outside the range, the extern name's characters, the conflicting types and values, and
  `host_params`' conflicting input names; its conflicting output names name no rule and stay unset):
  `host-parameter`.
- `lower/unit/ext.rs`: `external-method` at the message edge that is not a float into a C external's signal inlet
  past the first; `control/classes.rs`: `host-parameter` at `check_hvcc_rejects`' conflicting input parameter and
  event names.

`control.rs`' re-exports of the constants, `control/host.rs` and the driver are unchanged. Left unset: the pd modes'
case-variant `list` type, whose words read as `refused`. No set text, in either mode's words, holds an earlier rule's fragment, but for `PD_TEXT_FROMLIST_REFUSAL`,
which is set as the earlier rule's `no-table-name`.

Check: the 111 rows whose `refused` check names one of the six codes (no row names `external-method`), with the
debug build, 111 passed; the two `lower/unit/ext.rs` rows of the message into `bob~`'s signal inlet 1 with that site
set, 2 passed, printing `[external-method]`; a probe of `list APPEND` and `list foo` with the debug build in each
mode, `list-function` but for the pd modes' `list APPEND` (`refused`, as before), the field check passing; the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and
`same-errlist=0` each; `cargo test` 4,312 passed, as the base, with and without the
two sites set.

**Step 12, built.** Every site of `control-source`, `control-target`, `message-loop` and `queue-class` sets `code` by
the builder at the refusal, a constant at each raising use, file by file:
- `control/plan.rs`: `control-source` at the edge from a box the static schedule takes no message from,
  `control-target` at the edge into a box it sends none to.
- `control/sim.rs`: `control-target` at the message into a class the static schedule does not run;
  `message-loop` at `loop_analysis_refusal` (`LOOP_ANALYSIS_REFUSAL`, the one builder of a bound analysis's loop
  refusal, so its callers in `build_queue.rs`, `timed.rs`, `bounds.rs`, `range.rs`, `pipebound.rs`, `rule_t.rs` and
  `t4.rs` need no edit), at the `list` that receives a message while its own output is propagated, at the two texts of
  an `until` loop no bang stops (the count-limit text beside the second names no rule and stays unset), at the `del`
  reached from more than one instant, and at `sim_depth_err`'s loop text (`SIM_LOOP_REFUSAL`); its depth text
  (`sim_depth_refusal`) names no rule and stays unset.
- `control/qsim.rs`: `message-loop` at `loop_refusal` (`QUEUE_LOOP_REFUSAL`), `depth_refusal`'s two texts
  (`QUEUE_DEPTH_REFUSAL`) and the bang into an `until` nothing stops (`PD_UNTIL_UNSTOPPED_REFUSAL`); `queue-class` at
  each raising use of `QUEUE_OBJ_REFUSAL` (six), `QUEUE_SYMID_REFUSAL` (three), `QUEUE_SYMID_ROUTE_REFUSAL` (two)
  and `HV_TABWRITE_SET_REFUSAL`.

`control/host.rs` and `control/symvals.rs` only define the constants and are unchanged, as are `control.rs`' and
`params.rs`' lists of them and the driver. `QUEUE_UNOP_REFUSAL` is raised nowhere; `symvals.rs`' and `plan.rs`'
reads of `QUEUE_DEPTH_REFUSAL` and `PD_UNTIL_UNSTOPPED_REFUSAL` compare a text and raise none. Left unset: the four
texts that hold an earlier rule's fragment, which `classify` reads as that rule's code: `QUEUE_REMOTE_REFUSAL`
(`send-receive`, a later step), the twelve uses of `QUEUE_VALUE_REFUSAL` (`symbol-value`, a later step);
`QUEUE_TABSET_REFUSAL` and `PD_SYMATOM_RTSEL_REFUSAL` keep the codes steps 10 and 11 set (`table-access`,
`runtime-symbol`). No other set text, in either mode's words, holds an earlier rule's fragment.

Check: the 395 rows whose `refused` check names one of the four codes, with the debug build, 395 passed; the release
irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,314
passed, as the base.

**Step 13, built.** Every site of `class-not-lowered` sets `code` by the builder at the refusal, a constant at each
raising use, file by file:
- `control/classes.rs`, the class check (`check_node_class`): the pd modes' connected or named `listbox`
  (`PD_LISTBOX_REFUSAL`), a `#X` record, a class lowered only as an unconnected box (`table` with a name), an empty
  box with a connection, a `$` in a class name, a class hvcc knows that pdlang does not lower, and in the pd modes a
  class hvcc does not know (hvcc mode keeps `hvcc-unknown-class` there). The pd modes word a class's text by what Pd
  does with it (`pdtree::pd_class_text`, picked at the class check since step 23), and for an excluded or a deferred
  class of docs/VANILLA-SCOPE.md the words read as `outside-scope`, so in those modes the code was set only for
  another class (`pdtree::pd_class_not_lowered`; the other since step 24a).
- `control/hostgui.rs`: the hvcc-mode queue's message into a listed `listbox` that it does not take.
- `control/plan.rs`: the static schedule's pd-mode `listbox` placeholder (`bmc_class_refusal`, the
  `PD_LISTBOX_REFUSAL` of `msg::pd_placeholder_reason`, its one text).
- `control/qsim.rs`: the three refusals of a pd-mode `list`'s run-time right inlet (`pd_list_set_q`,
  `host::queue_list_right_refusal` and its `_at` form with what differs, whose stored atoms are constants).
- `pdtree.rs`: the pd modes' `pd @hv_obj` box whose canvas holds no box (`PD_HV_IR_OBJECT_REFUSAL`); hvcc mode's
  keeps `hvcc-ir-object`.

`control/host.rs`, `msg.rs` and `sim.rs` only define the texts or raise none of this code and are unchanged, as are
`control.rs`' re-export of `B50_NOT_LOWERED` and the driver. Left unset: the texts that hold an earlier rule's
fragment, which `classify` reads as that rule's code: a `bng` / `tgl` with a send / receive name (`send-receive`), the
message into a fed pd-mode `listbox` (`PD_LISTBOX_MSG_REFUSAL`, raised in `hostgui.rs` and `sim.rs`: `no-method`),
and in the pd modes an excluded or a deferred class (`outside-scope`, as in step 8); `trace`'s
text (`TRACE_TRACING_REFUSAL`) holds no fragment of this code and stays unset. `pd_class_text`'s texts in the pd-mode
rewording's patterns were not refusals.

Check: the 41 rows whose `refused` check names the code, with the debug build, 41 passed; a probe per class-check
branch the suite has no row of (two excluded classes, a deferred one, one vanilla Pd lacks, an empty box, a `#X
listbox` record) in each mode with the debug build, the field check passing and the codes as the base's release
build prints them; the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and
`same-errlist=0` each; `cargo test` 4,346 passed.

**Step 14, built.** Every site of `hvcc-undefined` but the control `expr` fold's sets `code` by the builder at the
refusal, a constant or a reason returned to a caller coded where it becomes the raised `Diag`, file by file:
- `control/ops.rs`: the control binop and unop evaluation's refusals: `int_of` (an `(int)` conversion C leaves
  undefined), `shift_count`, `max_min`'s +0 / -0 pair, the NaN result of `binop_eval` (`binop_nan_text`) and of
  `unop_eval`, and `binop_eval_raw`'s `(int)` conversions and int overflows of `div`, `%` and `mod`, its `mod` by
  an `(int)` 0, and Pd's `div` / `mod` overflows.
- `control/sim.rs` and `control/qsim.rs`: the constant binop / unop evaluations, which make the box's refusal anew
  from the reason's text, keep its code (`coded_as`); the static schedule's two NaN results of a binop
  (`binop_nan_text`) are coded where raised.
- `control/prims.rs`: `list_int_at`'s three texts (a symbol element, an element past the message's end, an `(int)`
  conversion) and `list_i32`'s overflow. Their raises, `sim.rs`' `list` method refusals (the `e` closures of the
  split and the store), keep the reason's code (`coded_as`), as they do for the `list store` texts of the family
  coded in `sim.rs`: the rebuild that frees a kept symbol's buffer, the stored pointer into another list's buffer,
  the `set` before the list's start.
- `control/sim.rs`, the static schedule's other refusals: the pd modes' `list store` method argument's `(int)`
  conversion, the control table index of 2^32 or more and the write past the end after a `set`, the lone `symbol`
  into `sel` / `route` / `swap` (`prims.rs`' `SWITCH_LONE_SYMBOL_REFUSAL`), the `pack` `s` slot fed from a list's
  buffer, the `random` seed (`RANDOM_SEED_RANGE_REFUSAL`, `control/timed.rs`), and the pd modes' `phasor~` and
  `osc~` phase that wraps to an undefined conversion.
- `control/qsim.rs`: the `random` seed, the lone `symbol` into `sel` / `route` / `swap`, and the three refusals of a
  delay or `pipe` period past hvcc's sample count (`QUEUE_PERIOD_REFUSAL`, `control/host.rs`).
- `control/build_queue.rs`: the `metro` period and the `__delay` period (`QUEUE_PERIOD_REFUSAL`) and the non-finite
  `__delay` time (`TIMED_MS_REFUSAL`).
- `control/timed.rs`: the `threshold~` dead time (`SIGCTL_DEB_REFUSAL`), `timed_ms_ok`'s non-finite time
  (`TIMED_MS_REFUSAL`) and the timestamp bound at both raises of `ts_refusal`'s text, hvcc mode's
  (`TIMED_TS_REFUSAL`) and the pd modes' (`TIMED_TS_PD_REFUSAL`, whose words keep the rule's fragment).
- `control/makefilename.rs`: the conversions (`mkfn_float`, `mkfn_symbol`, `mkfn_bang`, `raw`) return
  `PD_MKFN_RANGE_REFUSAL` as a `&str`, coded at the four raises (`range_refusal`).

`control/host.rs` only defines its constant and is unchanged, as are `control.rs` and the driver. The four texts of
the control `expr` fold (`expr/cfold.rs`: an `(int)` conversion, the two shift counts, the +0 / -0 `fmaxf` /
`fminf`) are step 15's (an `ExprError` carries its code). The suite's `<<` / `>>` rows are the
control binop's (`ops.rs`' `shift_count`), not the fold's. No set text, in either mode's words, holds an earlier
rule's fragment, in the pd modes' words either.

Check: the 30 rows whose `refused` check names the code, with the debug build, 30 passed; the release irdiff
base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,349 passed.

**Step 15, built.** Every site of `send-receive` and `symbol-value` sets `code` by the builder at the refusal, a
constant at each raising use, a reason returned to a caller coded where it becomes the raised `Diag`, file by file:
- `control/classes.rs`, the class check (`check_node_class`): a GUI box with a send / receive name, `send-receive`
  in every mode (the pd modes' words read as the same code).
- `control/hvinit.rs`: the send to `__hv_init` (`HV_INIT_SEND_REFUSAL`, both raises) and a GUI box with that
  receive name (`HV_INIT_GUI_REFUSAL`); `order_init` returns its explicit priority's refusal
  (`HV_INIT_PRIO_RANGE_REFUSAL`) as a `&str`, whose code `order_init_code` gives where it is raised.
- `control/msg.rs`: `bus_name_in`'s numeric name (the pd modes' words when its `pd` flag is set) and its words after
  the name (`MULTI_ARG_BUS_REFUSAL`),
  `augment_remote`'s two remote-message refusals (inside a sub-patch, fed from an outlet past 0), `send-receive`;
  `parse_msg_tokens_pd`'s symbol atom, `symbol-value`.
- `control/plan.rs`: the static schedule's connection into a control receive and into a send's right inlet, the
  loadbangs of a 1000-object patch (`LOADBANG_1000_REFUSAL`, `control/timed.rs`), a `bng` with a send / receive
  name, and the explicit loadbang priority (`order_init`'s text, `order_init_code`), `send-receive`.
- `control/qsim.rs`: the queue's `;` remote send (`QUEUE_REMOTE_REFUSAL`, `control/host.rs`), `send-receive`; the
  twelve uses of `QUEUE_VALUE_REFUSAL` (`host.rs`) in the value object, `send_hv_prim` and the two signal filter
  senders, `symbol-value`.
- `control/sim.rs`: a receive reached by `list store` `send` (`LS_SEND_RECV_REFUSAL`, `msg.rs`), `send-receive`;
  the `list store` `send` name that is not a symbol (`LS_SEND_NAME_REFUSAL`, its `e` closure keeping the code with
  `coded_as`), the `symbolatom` (`SYMBOLATOM_REFUSAL`, both raises), a symbol into `f` and into `pack`, the pd
  modes' symbol message into a numeric box (`pd_sym_sink_refusal`'s two texts), and the lifted input refusal
  (`lifted_input_refusal`, which returns a `Diag`): its `f` / `float` / `i` / `int` text and each text naming a symbol alone
  before the class (`a bang, a list or a symbol into`, `a list or a symbol into`) are `symbol-value`; its other texts
  (a symbol or a list holding one, a bang, a right inlet) read as `static-schedule` and stay unset.
- `control/expand.rs`: the `symbol` with a symbol argument (`SYMBOL_HASH_ARG_REFUSAL`) and two cases of one hash;
  `control/prims.rs`: `hash_refusal` (the same constant, raised in `sim.rs`) and a case Python reads as a number;
  `control/text.rs`: the symbol `text search` key compared by order (`PD_TEXT_SEARCH_SYMOP_REFUSAL`), coded at
  `search_const`'s raise and at the two queue raises. The pd-mode text of `SYMBOL_HASH_ARG_REFUSAL`
  (`SYMBOL_HASH_ARG_REFUSAL_PD`, picked at `expand.rs`' and `prims.rs`' raises since step 23b) reads as the same code.
- The control `expr` fold (`expr/cfold.rs`): the four `hvcc-undefined` texts of step 14 set the code on their
  `ExprError`, which holds an `Option<Code>` (`expr.rs`, kept by its `Diag`); `control/ctlexpr.rs`' `xerr` and the
  queue's `EXPR_QUEUE_REFUSAL` join return the coded `Diag`. The pd modes' `expr/pdfold.rs` refusals stay uncoded.

`control/host.rs`, `timed.rs` and `pdtree.rs` only define texts or patterns and are unchanged, as are `params.rs`
(its receiver priority beside `@raw` / `@owl` keeps the `host-parameter` its helper sets), `control.rs` and the
driver. Left unset: the run-time queue's raise of `order_init`'s text (`build_queue.rs` `bq_inits`), to a change of
that file; `sim.rs`' `pack` `s` slot fed from a list's buffer keeps step 14's `hvcc-undefined`.

Check: the 34 rows whose `refused` check names one of the two codes, with the debug build, 34 passed; a probe per
fold refusal the suite has no row of (`[expr 1 << 40]`, `[expr int(3e9)]`, `[expr max(-0.0, 0.0)]` and a `max` of a
loadbang's `-0 0`, `[expr $i1 << 40]`) in hvcc mode with the debug build, the field check passing and the stderr as
the base's release build prints it; the release irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0`
and `same-errlist=0` each; `cargo test` 4,359 passed.

**Step 16, built.** Every site of `hvcc-port` whose text holds one of its fragments sets `code` by the builder at
the refusal (`cerr::<Diag>(n, ..).code(..)`, `diag!(..).code(..)`), file by file:
- `lower/delay.rs`: a connection into a `delwrite~` inlet past 0 (`build_writer_edges`) and into a `delread4~` /
  `vd~` inlet past 0 (`build_vds`).
- `lower/filters.rs`: a connection into an inlet past 0 of a `libs/pd` `log2` chain (`powtodb~` ...) and of a
  one-inlet signal unop (`dbtorms~` ...).
- `lower/resolve.rs`: `vline~` and `line~` outlets past 0, `wrap~`, `samphold~`, the two-inlet real filters, `biquad~`
  and the four-inlet complex filters' inlets; `adc~`'s incoming connection in hvcc mode only, as the pd modes'
  words of it (`resolve_adc`, picked at the site since step 23) read as `message-into-signal`.
- `lower/sendrecv.rs`: an edge into a `catch~`.
- `control/desugar.rs`: the cyclone bitwise signal objects' and `pow~`'s lets, and the expansion's inlet and outlet
  past a class's ports (`expand_values`), which every mode words alike; `control/queue_libs.rs`: the queue
  expansion's two of those.
- `control/plan.rs`: the static schedule's message into a `sig~` / `osc~` inlet past its count in hvcc
  (`bmc_classify_edge`).
- `control/sim.rs` (19) and `control/qsim.rs` (20): the static schedule's and the run-time queue's message into an
  inlet a box does not have, the control binop and unop, a number box, `__list`, `__tabread`, `__tabwrite`,
  `__var`, `__if`, `__random`, `pack`, `symbol`, `symbolatom`, `print`, `line~`, `phasor~`, `oscformat` / `oscparse`, `timer`,
  `tabwrite~`, `vline~`, `__delay`, `pipe` and `line` among them; `control/symvals.rs` (8): the pd modes'
  `pack`, `sel`, `route`, `symbol`, `symbolatom`, `send` and `value`.
- `control/ctlexpr.rs` (the control `expr`'s inlet past its count, two raises), `elsereceiver.rs` (three),
  `bag.rs`, `pdctlline.rs`, `poly.rs`, `timed.rs` and `vu.rs` (one each); `control/hostgui.rs` and `sim.rs`' `listbox`
  inlet past 0, coded at the call of `listbox_err`, whose other texts read as `no-method`; `control/samplerate.rs`'
  inlet past the first, coded at the call of its `err`.

The inlet texts name no mode and the pd modes' words differ from hvcc mode's only for `adc~`'s, so a pd-mode site (`pd_pack`,
`pd_route1_q` ...) reads as the code there too; the `tgl` row of `fbat` in libpd and pdlang mode checks one with the
debug build. `control/msg.rs`, `pdtree.rs`, `control.rs`
and the driver are unchanged. Left unset: the inlet texts of `expr~` / `fexpr~` (`lower/sigexpr.rs`, four), the
control `expr`'s connection check (`ctlexpr.rs` `check_expr_boxes`), `slop~` and the cyclone signal objects
(`resolve.rs`), whose `{}` is a count, so no fragment of the code is in the text and `classify` names them
`refused`; `tabsig.rs`' two connection texts keep the `table-access` their helpers set, and `pdtree.rs`' `#X
connect` and `lower/build.rs`' `dac~` inlet keep `bad-connection`. `vline.rs`' inlet text is returned and never
raised.

Check: the 31 rows whose `refused` check names the code, with the debug build, 31 passed; the release irdiff base vs
branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,363 passed.

**Step 17, built.** Every site of `static-schedule` whose text reads as the code sets it by the builder at the
refusal, a constant at each raising use, file by file:
- `control/msg.rs`: `class_reason_refusal`, the static schedule's refusal of a box for its class-level reason, codes
  each of `STATIC_CLASS_REFUSALS` but `STATIC_SIGNAL_READ` (`signal-into-control`) and `STATIC_NOT_PART` (a
  placeholder box's, `refused`); the timed path's `TIMED_QUEUE_REFUSAL` (`metro`, a control `line`) through
  `timed.rs`' `timed_queue_refusal`, in hvcc mode only, as the pd modes' words of it (`TIMED_QUEUE_REFUSAL_PD`,
  picked at the site since step 23) read otherwise; Pd's
  old dial keeps `old-dial`. `parse_msg_tokens_pd`'s message box with `,` or `;`.
- `control/plan.rs`: a class-level reason (`bmc_class_refusal`) and a receive's (`bmc_recv_refusal`) through
  `class_reason_refusal`, a loadbang or `bng` with an input, and the message box with `,` or `;` (`SEQ_REFUSAL`) that
  reaches a signal object.
- `control/timed.rs`: a `del` / `pipe` that re-arms itself (`check_self_rearming`, both raises), and
  `control/ctlexpr.rs`: a control `expr` reached from a dispatch (`EXPR_STATIC_ONLY` joined with
  `TIMED_QUEUE_REFUSAL`, both raises), each through `timed_queue_refusal`, hvcc mode only.
- `control/build_queue.rs`: the run-time queue's loadbang with an input (`bq_inits`).
- `control/fudi.rs` and `oscpkt.rs`: a symbol whose bytes are not UTF-8 (`sym_name`); `sim.rs`' `fudiparse` /
  `fudiformat` / `oscparse` / `oscformat` raise their reasons with `coded_as`, so a code set there is kept.
- `control/sim.rs`: `list tosymbol`'s character code (its `list` wrapper keeping the code with `coded_as`), a list and
  an empty list into a signal object, the control binop, unop and number box, a `list` (`LIST_DEL_REFUSAL`) and a
  value object (`VALUE_DEL_REFUSAL`, three raises) reached from a scheduled del bang, `unpack`'s type mismatch
  (`PD_UNPACK_TYPE_REFUSAL`, two raises), the message box (`SEQ_REFUSAL`), a control send, a `print`, a bound send
  (three texts), `sel`'s right inlet (two), a message box's editing methods, `until`'s symbol and non-finite count,
  and the lifted input refusal's texts that name a symbol or a list holding one, a bang or a right inlet (its texts
  naming a symbol alone keep `symbol-value`). `Sim::pd_error_post`, which refuses a Pd post from a scheduled dispatch,
  takes its refusal as a `Diag` and keeps its code: the badarg, `$k` range, `list store` and `fudiparse` dollar posts
  and a send to a name no object is bound to code theirs.

`control/params.rs` (a `contains` pattern), `pdctlline.rs` (its two raises read as `no-method`), `pdtree.rs`
(a pattern of the pd-mode rewording, deleted by step 23b), `control/warn.rs` (a re-export), `control.rs` and the driver are unchanged. Left unset: the
Pd posts whose words hold an earlier rule's fragment (`list split`'s and a signal object's inlet errors, `"inlet:
expected`; the `no method for` posts of a class, a `value` box's methods, `oscparse` / `oscformat` and the pd-mode
`pack`, whose callers' words are of several codes), `until`'s count past its rounds (`is more than the`,
`bad-argument`) and its count past the message budget (no fragment, `refused`); `desugar/canvasmeth.rs`' canvas
method refusal, raised by the class check from a node's text and holding no fragment of the code.

Check: the 53 rows whose `refused` check names the code, with the debug build, 53 passed (a pd-mode one, the
`list tosymbol` character code in libpd and pdlang mode, among them); the release irdiff base vs branch in hvcc,
libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,371 passed.

**Step 18, built.** Every site of `no-method` whose text reads as the code sets it by the builder at the refusal, a
constant at each raising use, file by file:
- `control/text.rs` (20): the run-time queue's `text` boxes' message refusal (`PD_TEXT_MSG_REFUSAL`) in `text
  define`, `get`, `set`, `insert`, `delete`, `size`, `search`, `fromlist`, `sequence` and a named text's; `seq_doit`'s
  three raises, a `&'static str` returned through `seq_states`, coded where `pd_text_seq_q` makes it a `Diag`.
- `control/sim.rs` (16): `list fromsymbol`'s and `list tosymbol`'s other selector, `until`'s right inlet and its
  list, a signal object's inlet error from a scheduled del bang (through `Sim::pd_error_post`, which keeps the code),
  `value`'s messages (five), the bang into `sel` / `moses` or another class from a scheduled del bang, `symbol`'s
  right inlet, `listbox` (at the call of `listbox_err`), the pd-mode `pack` and `trigger`'s other message.
- `control/qsim.rs` (12): the pd-mode `pack`, `value`, `list store`'s right inlet, `tabplay~`, `tabwrite~`,
  `delread~`'s delay inlet, `pipe`, and `array`'s messages (a table-name inlet, `pd_array_q_at`'s refusal closure,
  `array set`, `array quantile` / `random`, a run-time table name).
- `control/symvals.rs` (6): `trigger`'s `s` outlet, the queue's `pack`, a nameless `send`'s and `value`'s name inlet,
  `value`'s message, and `symbol`'s right inlet (`pd_symbol_in1`, a `&'static str` coded at its one raise).
- `control/pdctlline.rs` (2), `soundfiler.rs` (2: a method other than `read`, a `read` Pd answers with its usage
  error), `prims.rs` (the static check of a table-name inlet), `hostgui.rs` (`listbox`, at the call of
  `listbox_err`), `samplerate.rs` (at the call of its `err`), `timed.rs` (`pipe`), `vu.rs` (one each).
- `lower/sigexpr.rs`: a signal or a message other than a float into a `$f` / `$i` inlet of an `expr~` and an
  `fexpr~` (the pd modes).
- `expr/boxes.rs`: `FEXPR_PD_CONTROL_INLET`'s two raises, each an `ExprError` carrying the code. `pd_fexpr_box`
  returns a `Diag` (it returned a `String`, which dropped the code), its rewording of an `ExprError` keeping that
  error's code; its callers need no edit.
- `pdtree.rs`: ELSE's `canvas.edit` fed other than a bang, a loader refusal (coded as step 12 coded `#X connect`'s;
  the driver names a loader refusal by its text).

No refusal: `libs.rs`' `PD_LIB_MIDIOUT`, an abstraction's patch text whose message box holds `no method for \$1`
(the census reads it as a patch text and lists no `control/queue_libs.rs` site of the code). Left unset:
`desugar/iemmeth.rs`' GUI method refusal, put into a refusal node whose text the class check (`classes.rs`) raises, its texts of several codes.
`pdtree.rs`' `#X` record Pd's canvas has no method for, a load warning: the records the loader refuses
(`refuse_unknown`, `parse_for`'s errors) are the canvas commands and typed messages, whose texts hold no fragment of
the code. The earlier rules' sites keep their codes (`sel`'s and `route`'s run-time selector, `runtime-symbol`; the
queue expansion's inlet and outlet past a class's ports, `hvcc-port`; a symbol into a number box, `symbol-value`).
The `no method for` texts of `desugar/canvasmeth.rs` and `desugar/sigset.rs` are warnings' (`Warning::new`), not
refusals. `control/msg.rs`, `pdmetro.rs`, `expand.rs`, `pdtree/boxindex.rs`, `control.rs` and the driver are unchanged.

Check: the 28 rows whose `refused` check names the code, with the debug build, 28 passed; the release irdiff base vs
branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,377 passed.

**Step 19, built.** Every codegen and front-end site of `bad-argument` whose text reads as the code sets it by the
builder at the refusal (`diag!(..).code(..)`, `err::<Diag>(..).code(..)`, an `ExprError` with `.code(..)`), file by
file:
- `lower/resolve.rs` (12): `osc~`'s and `phasor~`'s (three) frequency, `clip~`'s bounds, `lop~`'s and `hip~`'s
  cutoff, the real and complex filters' coefficients, `vcf~`'s q, and the hvcc-mode creation arguments of a maths
  abstraction (`resolve_math`) and of a cyclone abstraction whose body reads none.
- `lower/filters.rs` (4): `bp~`'s arguments, `biquad~`'s argument count and coefficient, the `log2` family's
  hvcc-mode creation arguments. `lower/delay.rs` (3): a delay time that is not finite, twice, and a numeric table
  name. `lower/unit/region.rs`: a `send~` / `receive~` naming no symbol in a reblocked canvas.
- `lower/build.rs`: the `inf` / `nan` creation-argument text, which `pdparse.rs`' `check_nonfinite_args` returns as
  a `String`, coded at its one raise (its control tests compare the `String`; `pdparse.rs` is unchanged).
- `expr.rs` (3): a bare symbol, an empty expression and an empty expression between `\;` separators, each an
  `ExprError` carrying the code. `expr/pdfold.rs`: `pd_parse_err`'s pd-mode empty expression, coded where it is
  reworded, so the control `expr`'s (`ctlexpr.rs`, unchanged: its rewording keeps an `ExprError`'s code), the
  `expr~`'s and the `fexpr~`'s rewordings keep it; its other rewordings (a bare name, a construct this fold does
  not build) read as `refused` and stay uncoded. `expr/boxes.rs`: `pd_sig_expr_box` returns a `Diag` (it returned a
  `String`, which dropped the code), its rewording of an `ExprError` keeping that error's code; its callers need no
  edit.

Left unset: `lower/sigexpr.rs`' rewording of `pd_simplify`'s error, a fold trap of `pdfold::eval` that carries no
code. The earlier rules' sites keep their codes (`lower/delay.rs`' delay time that is not a number or not positive,
`delay-line`; `dac~`'s and `adc~`'s channel argument, `io-channel`; `lower/eval/tabsig.rs`' table refusals,
`table-access`). `pdtree.rs` (a pattern of the pd-mode rewording, deleted by step 23b), `signal.rs`, `lower/eval/tabsig.rs` and the driver
are unchanged.

Check: the 151 rows the debug build checks, 157 passed, 0 failed; the release irdiff base vs branch in hvcc, libpd
and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,381 passed.

**Step 20, built.** Every control-layer site of `bad-argument` whose text reads as the code sets it by the builder at
the refusal (`cerr::<Diag>(n, ..).code(..)`, `diag!(..).code(..)`, `Diag::from(..).code(..)`), a refusal another
error rewraps keeping its cause's code (`coded_as`), file by file:
- `control/prims.rs` (22): the `array` / `table` / `text` boxes' argument refusals, `pd_array_data_skip`'s points
  errors and its capacity, `pd_array_spec_on`'s two capacity refusals, a `text`'s `set` with no argument;
  `pd_mtab_add` and `pd_sendtab_init` keep their cause's code. `pd_route_types` returns a `&'static str` its three
  callers (`sim.rs`, `symvals.rs` twice) make a `Diag` through `pd_route_refusal`, which codes only its float
  argument and pointer texts.
- `control/msg.rs` (8), `text.rs` (8: the queue `text` boxes' `PD_TEXT_ARGS_REFUSAL`, and `search_keys` /
  `seq_cfg`, which return a `&'static str`, coded where `text_box` raises them by `text_args_refusal`),
  `expand.rs` (7), `build_queue.rs` (5, with `params::pd_thr_args`' `String`, coded at its raise), `dollsym.rs` (5),
  `plan.rs` (5), `timed.rs` (5).
- `control/ext.rs` (4: the creation check, the table check's two, a size that is not finite; `heap_ctor` keeps its
  cause's code) and `ext_q.rs` (its six rewraps of the creation, shape and heap checks keep their cause's code),
  `qsim.rs` (4, `pd_tab_q_at` keeping its cause's code), `fudi.rs` (3), `oscpkt.rs` (3), `params.rs` (3, a
  parameter annotation missing its value among them), `queue_libs.rs` (3, and a creation argument refusal coded
  where it is raised), `classes.rs` (the same creation argument refusal), `ops.rs` (2), `soundfiler.rs` (2),
  `makefilename.rs`, `sim.rs` (the `until` count past its rounds, left by step 17), `symvals.rs` (`pd_array_rt_init`
  keeping its cause's code).

Not edited: `ctlexpr.rs`' rewording of the control `expr` parse error, which rewords parse errors of several codes
and keeps the `ExprError`'s code (`with_code`), the code set by step 19 on the front end's parse error. Left unset:
`ext.rs`' size outside its range, whose text reads as `refused`, and its descriptor parse
errors, which the descriptor loader joins into a `String` with the descriptor's name. `params.rs`' host parameter
refusal keeps `host-parameter`. `pd_creation_arg_refusal` stays uncoded, its two raises coding it, as its test
compares it with an uncoded `Diag`. The earlier rules' sites keep their codes. `desugar/iemmeth.rs`, `control.rs` and
the driver are unchanged.

Check: the 151 rows the debug build checks, 157 passed, 0 failed; the release irdiff base vs branch in hvcc, libpd
and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,379 passed.

**The other fields, one reader per step.**

21. **`node`, `class` and `edge`**: set by the helpers of 1.2 (no call edited) and at the `connects to inlet` sites
    (`lower/build.rs:220`, `:259`); the driver places a refusal (`diag.rs` `lowering_at`, `queue_cause_first`),
    chooses the node to neutralise (`mod.rs:465`) and tells an artefact (`mod.rs:522`) from the fields. Files: the
    helpers' 9, `driver/diag.rs`, `driver/mod.rs`.

**Step 21, built.** The helpers of 1.2 that write the box their text starts with set `node` and `class` by the
builder `Diag::at_node`, no call edited: `control/msg.rs` `cerr` (the class `(empty)` for a box with no name, as its
text writes it), and through it `params.rs` `ext_err` and `build_queue.rs` `targets_refusal`'s arm with a box;
`hostgui.rs` `listbox_err` (`listbox`), `samplerate.rs` `err` (`samplerate~`), `lower/eval/tabsig.rs` `refuse`,
`refuse_hv`, `refuse_hvw` and `refuse_w`, and `lower/switch.rs`' and `lower/unit/region.rs`' `err`.
`prims.rs` `pd_array_refusal` and `targets_refusal`'s arm with no box write no `(node N)` and set nothing. The one
join that writes another box first, `lower/filters.rs`' binop text around a table reader's refusal (`` +~ (node 9)
has no scalar arg and no signal on inlet 1: `tabread~` (node 11): ... ``), sets that box over its cause's; the other
`map_text` joins (`hv_order.rs`, `sendrecv.rs`, `signal.rs`, `build.rs`, `classes.rs`, `params.rs`, `plan.rs`,
`qsim.rs`, `symvals.rs`) keep the box their cause starts with and are unchanged. `lower/build.rs`' two `dac~`
`connects to inlet` refusals (`dac_channel_map`) set `node` and `class` (`dac~`) and, by `Diag::at_edge`, `edge`:
the connection, its outlet too.

The driver: the field check reads `node` and `class` as the box the first line starts with, a backticked class
read whole (`` `@hv __var` ``, where it read the last word, `__var`), and checks `edge` against the `connects to
inlet` text (2.4). `lowering_at` takes a set `node` and `class` as the box it places the refusal at, and a set
`edge` as the connection whose `#X connect` record a flat patch's refusal is at; `queue_cause_first` takes `node`
and `class` as the static refusal's box the queue's cause is reached through. Where the driver first makes the
text's box the user's (`user_segment`: a library expansion's node made the box it replaced or its own class, a send
made from a message box's `;` part made that message box), it takes the box so made (`user_nodes_head`), as it
reads the made text. The text is still read where no field is set, for the other boxes a queue cause names
(`queue_cause_first`: the first placed box but the trigger's), and in `mod.rs`: `neutralise_target`'s other box of
a `block~` / `switch~` refusal and `artefact`'s neutralised boxes the text names are any of the text's boxes, a list
no field holds (as `node_refs` and `user_objects` read every box to print it), and `neutralise_target` starts from
the diagnostic's box, the one `lowering_at` took. `mod.rs` and `codes.rs` are unchanged.

Check: every `tests/patches` patch (9,136) compiled with the debug build in hvcc, libpd and pdlang mode, 0
compiles panic; the 1,647 rows with a `refused` check with the debug build, 1,654 passed, 0 failed; the release
irdiff base vs branch in hvcc, libpd and pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,391
passed.

22. **`cause` and the layers' own tests**, in two changes:
    - 22a, **`cause`**: every join of a static refusal and the run-time queue's refusal (`plan.rs:789`-`:801` and the
      others) sets `cause` instead of only joining the texts (the joined text kept); the driver's `queue_at` /
      `wants_queue_cause` read it. Files: `control/plan.rs`, `params.rs`, `host.rs`, the driver's `diag.rs`.
    - 22b, **`id`**, the control layer's own tests: the sites of 1.4 in `control/plan.rs`, `msg.rs`, `qsim.rs`,
      `sim.rs`, `symvals.rs` and `timed.rs` ask `e.id` (each tested constant given its `id` where it is raised).
    - 22c, **`id`**, the rest: the three list predicates (`params.rs` `is_new_queue_refusal`, `QUEUE_NEW`;
      `timed.rs` `is_new_timed_refusal`, `TIMED_NEW` and `SIGCTL_NEW`: 58 constants raised across 20 files), the
      codegen sites (`lower/delay.rs`' cascaded-delay retry, `lower/hv_order.rs`' `internal` cause), the route
      choice's two text tests the 1.4 command does not match (`plan.rs`' `STATIC_RUNTIME_TIMED_REFUSAL` and
      `VCF_Q_STATIC_REFUSAL`, read by `e.text().contains`), and the driver's `mod.rs:427`-`:441` (`NO_INPUT`,
      `UNREAD`, raised in `lower/build.rs`, `filters.rs`, `delay.rs`) and `help.rs:40` (`MULTI_ARG_BUS_REFUSAL`:
      its texts are the `&str`s `mod.rs`' `lowering_diagnostic` passes, so it reads `id` when `mod.rs` passes the
      `Diag`s). `QUEUE_NEW` read by `id` names `PD_SEND_LOOP_NOTE` beside `QUEUE_DEPTH_REFUSAL` (a noted depth
      refusal takes the note's `id`, step 22b).

**Step 22a, built.** The ten joins of a static refusal and the run-time queue's (or the class check's) own refusal,
`<static>; the run-time control queue refuses it: <cause>`, are made by one helper, `control/host.rs` `queue_refuses`
(beside `QUEUE_REFUSES_IT`), through the builder `Diag::joined` (`crates/pdlang-front/src/diag.rs`): it writes the
text as the joins wrote it, sets `cause` to the queue's refusal with its own fields, and keeps the static refusal's
`node` and `class`, the box the joined text starts with (the field check agrees), and its `id` (step 22c); its code
and other fields are not kept, as the joined text's code is read from its cause first. The joins: `plan.rs`' lifted-input fallback
and host-receive branch, the six of `ControlPlan::build` (the timed entry of `STATIC_RUNTIME_TIMED_REFUSAL`, the
`vcf~` / `biquad~` entry's class check and queue, the `env~` entry's class check and queue, the `TIMED_QUEUE_REFUSAL`
arm), `midi_signal_plan`'s and `params.rs` `param_signal_refusal_with`, those two still taking the cause's code by
`coded_as`. The host-receive branch, which read the queue's cause as the text after the refusal's last separator,
takes the innermost `cause` of a refusal that joins one, the text where none is set.

The driver takes `cause` where it is set and reads the text where it is not: `queue_at` splits the trigger (the text
before the separator, as before) from the cause, the field's text (in the user's words for the diagnostic, by the same
`user_nodes` as the queue's own refusal); `wants_queue_cause` takes the refusal and is false for one with `cause`
set; `message_code` reads that the refusal joins a cause from the field. `codes.rs` `assign` stays a text reading:
it classifies the finished diagnostic's message, the user's words of the whole text, where no `Diag` is at hand, so
a field reading would be a second path beside it; `classify`, which it calls, is deleted with the readers (step 24).

Check: every `tests/patches` patch (9,136) compiled with the debug build in hvcc, libpd and pdlang mode, 0
compiles panic, and in a build that also compared each new reading with the text's, the host-receive branch's 216
joined refusals had an innermost `cause` equal to the text after the last separator and `queue_at`'s 1,032 set
causes, in the lowering's and the user's words, equal to the text after the separator; the 1,647 rows with a
`refused` check with the debug build, 1,654 passed, 0 failed; the release irdiff base vs branch in hvcc, libpd and
pdlang mode, `differing=0` and `same-errlist=0` each; `cargo test` 4,394 passed.

**Step 22b, built.** `Diag::is(id)` and `is_any(ids)` read the field, the id string the constant's name (2.1);
`Diag::id_of` gives a wrap of a refusal its `id`. The sites that ask it:

- `control/plan.rs`: the host-receive branch's unstopped `until` (`PD_UNTIL_UNSTOPPED_REFUSAL`, of the queue's
  cause), the timed path's `TIMED_QUEUE_REFUSAL` tests (`queue_later` and the arm that asks the queue),
  `queue_names_cause`'s three pd-mode refusals (`PD_LIST_SYM_QUEUE_REFUSAL`, `PD_FUDI_QUEUE_REFUSAL`,
  `PD_OSC_QUEUE_REFUSAL`; its `is_new_queue_refusal` is 22c's), `build_mode_lift`'s `C52_NEW` (now the two ids,
  `LS_SEND_NAME_REFUSAL`, `LS_SEND_RECV_REFUSAL`) and both `LINE_TICKS_REFUSAL` tests (`build_on_stack`, the
  route measure).
- `control/msg.rs` `static_ls_artifact`: `LS_SEND_STATIC_REFUSAL` (the static schedule's `list store` `send` text,
  inline in `sim.rs` before, now a constant there) and `SYMBOL_HASH_ARG_REFUSAL`.
- `control/qsim.rs` `send_plain_err`: the unplaced flat-statement refusal (`QUEUE_FLAT_STMTS_REFUSAL` with no
  `node`, the raise of `QSim::push`; the text test was its exact length), and a synthetic box's own refusal, now its
  `node` and `class` (H2); its `(inside` test stays a text reading, as no field says an enclosing frame named the
  user's object already (`map_text` keeps the box).
- `control/sim.rs` `pd_until` (`SENDS_BLOWUP`, the fan-out bound's refusal, its text made from the constant),
  `control/symvals.rs` `send_loop_note` (`QUEUE_DEPTH_REFUSAL`; the noted refusal takes `PD_SEND_LOOP_NOTE` as its
  `id`, so the test that it is not noted yet is the same reading, and both depth raises hold "synchronous message
  loop"), `control/timed.rs` `explore_timed` (`TIMED_BOUND_REFUSAL`).

The raises given an `id`: `qsim.rs` (the `until`, the three pd-mode classes, both flat-statement raises, both depth
raises), `timed.rs` `timed_queue_refusal` (every raise of `TIMED_QUEUE_REFUSAL`: `msg.rs` `class_reason_refusal`,
the self-rearming check, `ctlexpr.rs`' two) and the three timed-bound raises, `sim.rs` (the two `list store` `send`
texts, the receive's, the fan-out bound), `expand.rs` and `prims.rs` (`SYMBOL_HASH_ARG_REFUSAL`), `pdctlline.rs` and
`plan.rs` (`LINE_TICKS_REFUSAL`). Two wraps on the way keep it (`Diag::id_of`): `sim.rs`' `list` method wrap (a
new text coded as its cause) and its `(inside ...)` wrap of a synthetic box's refusal.

Left as text readings, each for its reason: `plan.rs`' `vline~` arm asks whether the queue's refusal names
`vline~` anywhere (`vline.rs`' shape refusals are `String`s, and a refusal of another box may name it), no one
constant, and no compile of `tests/patches` reaches it; `sim.rs`' synthetic box's own refusal, whose
`(inside ...)` wrap is a new text with no `node`, which an enclosing frame of the same box wraps again from the
text (the field reading disagreed on two hvcc-mode compiles, `hvrefused/e07_list_reentrant.pd` and
`lstpd/lspd_a_reentrant.pd`); `pdtree.rs`' `HV_OBJ_RESTORE_MISSING_ARG`, whose dollar resolvers return a `String`
(their tests compare it) and whose site cuts the message's lead from the text. `help.rs` moves to 22c.

Check: a build that compared each new reading with the text test it replaces (panicking on a disagreement)
compiled every `tests/patches` patch (9,136) in hvcc, libpd and pdlang mode, 0 compiles panic, with these
comparisons (true / false): `until` 4 / 1,011, `queue_later` 1,785 / 1,370, the timed arm 1,785 / 1,314,
`queue_names_cause` 40 / 318, `C52_NEW` 8 / 22,188, `LINE_TICKS_REFUSAL` 0 / 10,292, `static_ls_artifact` 8 / 120
and 46 / 74, the flat statements 0 / 424,175, the queue's own box 1,813 / 241,076, `SENDS_BLOWUP` 44 / 0,
`send_loop_note` 6 / 210, `TIMED_BOUND_REFUSAL` 74 / 152; the 1,641 rows with a `refused` check, 1,648 passed, 0
failed; `cargo test` 4,394 passed. With the final debug build (no comparison) the same patches, 0 compiles panic,
and the same rows, 1,648 passed, 0 failed; the release irdiff base vs branch in hvcc, libpd and pdlang mode,
`differing=0` and `same-errlist=0` each; `cargo test` 4,394 passed.

**Step 22c, built.** The three list predicates read the field: `QUEUE_NEW` (`params.rs`), `TIMED_NEW` and
`SIGCTL_NEW` (`timed.rs`) are lists of ids, and `is_new_queue_refusal` / `is_new_timed_refusal` take the `Diag` and
ask `Diag::holds_any`, which reads the ids of the refusal and of every cause it joins, as the text reading found a
constant anywhere in a joined text; `Diag::joined` keeps the static refusal's `id` for that. `QUEUE_NEW` names
`PD_SEND_LOOP_NOTE` beside `QUEUE_DEPTH_REFUSAL`. Each of the 56 listed constants is given its `id` at every raise
(`.id(..)` after the raise's builder; a raise that picks its text by the mode, `SIGCTL_LET_ORDER_REFUSAL[_PD]`,
`SIGCTL_MANY_REFUSAL[_PD]`, `TIMED_TS[_PD]_REFUSAL`, the slots bound's `QUEUE_[PD_]SLOTS_REFUSAL`, picks its `id`
with it; `midi_signal_plan` takes its refusal's text and `id` together; `pd_thr_args` returns a `Diag`, so its
`SIGCTL_ARGS_REFUSAL` reaches the queue with its `id`). `QUEUE_UNOP_REFUSAL`, raised nowhere, is deleted.
`control/ext_q.rs`' two `QUEUE_TARGETS_REFUSAL` raises take theirs with the externals queue's next change.

The other sites that read a refusal's words:

- `control/plan.rs`' route choice: the `tabread~` / `tabosc4~` table test (`HV_TABREAD_REFUSAL`,
  `HV_TABOSC_REFUSAL`, raised in `plan.rs`, the ids written by `stringify!`, as an `HV_` word in a string literal is
  an hvcc C name to the driver's scan of diagnostic texts), the run-time timed class (`STATIC_TIMED_CLASS`, the id
  `msg.rs` `class_reason_refusal` gives that reason: `STATIC_RUNTIME_TIMED_REFUSAL` is its text) and the `vcf~` q
  test (`VCF_Q_STATIC_REFUSAL`, raised in `plan.rs`) ask the field.
- `lower/delay.rs`' cascaded-delay retry asks `CASCADE_ORDER` (the two refusals of a delay-line read feeding another
  table's writer) and `CASCADE_SEND_READ_CAUSE` (whose text also says "cascaded delay lines"); `lower/hv_order.rs`
  `hv_snap_order` asks `SIGNAL_ORDER_INTERNAL`, the id of `HvGraphs::before`'s four failures of the model itself.
  These refusals have no text constant: the id names the message.
- The driver: `mod.rs` `artefact` and `readers_gone` take the `Diag` and ask `DAC_NO_INLET` (`lower/build.rs`),
  `NO_SIGNAL_ON_INLET` (`lower/filters.rs`' binop wrap, which sets it over its cause's) and `DELWRITE_UNREAD`
  (`lower/delay.rs` `build_unread`), reading the table's name from the text, which no field holds; `help.rs`
  `lowering_help` takes the refusal and the queue's cause as `Diag`s and asks `holds_any` of
  `MULTI_ARG_BUS_REFUSAL` (`msg.rs` `bus_name`).

Left as text readings: `plan.rs`' two lists of pd-mode table refusals (`PD_TABLIST_*`, `PD_GARRAY_METHOD_WHY`,
`PD_TABCONST_*`, asked of the queue's refusal of a patch that sends to a table): their raises are in `prims.rs`,
`sim.rs` and `qsim.rs`, one through a `Result<_, &str>` (`prims.rs` `PD_TABLIST_INDEX_REFUSAL`), and the
`garray` method texts are made by `format!` around the constant in `prims.rs`; they take their ids with those
files' next change.

Check: a build that compared each new reading with the text test it replaces (panicking on a disagreement, the
externals queue's ids applied) compiled every `tests/patches` patch (9,141) in hvcc, libpd and pdlang mode, 0
compiles panic, with these comparisons (true / false): `is_new_queue_refusal` 1,054 / 358, `is_new_timed_refusal`
(both callers) 246 / 1,118, the table test 43 / 18,998, the timed class 2,299 / 12,056, the `vcf~` q test 0 /
11,744, the cascaded-delay retry 63 / 319 and its send-read cause 3 / 2, the internal order cause 0 / 15, the
driver's no-input 244 / 3,783, unread table 46 / 3,044 and multi-word receive 2 / 9,987; the 1,641 rows with a
`refused` check, 1,648 passed, 0 failed. With the final debug build (no comparison) the same patches, 0 compiles
panic, and the same rows, 1,648 passed, 0 failed; the release irdiff base vs branch in hvcc, libpd and pdlang mode,
`differing=0` and `same-errlist=0` each; `cargo test` 4,398 passed.
23. **The pd-mode text chosen at the site**: the 8 calls rewording a finished text replaced by the site choosing its words
    from the mode (`refusal_text()`, `docs/DESIGN-mode-rules.md` 2.11) and its `id`; `pdtree.rs:1429` deleted. The one
    step here that makes text in a new place: its irdiff in the two pd modes is the step's whole proof.

**Step 23, built.** These sites pick the pd modes' words themselves (`refusal_text()`, or the `pd` flag their
caller already passes), byte for byte the words the rewording gave: the class check (`classes.rs`
`check_node_class`: the not-lowered text of a class through `pdtree::pd_class_text`, now public, the `#X` record,
unconnected-only, `$` and GUI-name texts; `check_hvcc_rejects`' top-level let, `TOPLEVEL_LETS_REFUSAL_PD`), so
`check_lowered_classes_env` rewords nothing; `expand.rs`' `abs_args` and its two `list` texts (`expansion_in`
and `list_case_refusal` take the `pd` of `expansion_mode`); `timed.rs` `timed_queue_refusal`
(`TIMED_QUEUE_REFUSAL_PD` in place of `TIMED_QUEUE_REFUSAL`, the `id` kept: `ctlexpr.rs` passes the constant inside
a longer text); `prims.rs` `table_defs`' numeric name; `params.rs` `host_params`' two extern sends;
`lower/resolve.rs` `resolve_adc` and `lower/sendrecv.rs` `SendRecvPlan::build`'s numeric name. The rewording
kept step 23b's fragments only. No id, code or route changes.

Check: a build that kept the old rewording beside the new one and panicked where it would still change a text
(at `check_lowered_classes_env` on the raw refusal; at the 5 kept calls, the new rewording against the old) compiled
every `tests/patches` patch (9,141) in hvcc, libpd and pdlang mode against the base build, `27423 compiles, 0
differing, 0 panicking`, and passed every unit test; the final debug build the same, `0 differing, 0 panicking`;
the 1,641 rows with a `refused` check, 1,648 passed, 0 failed; the release irdiff base vs branch, `differing=0`
in each mode (hvcc 4,811 comparisons, libpd 6,241, pdlang 6,201). `dev queue-diag --all`'s census
(`params.rs` `queue_census`) is not reworded: its lines of a moved site now carry the pd modes' words.

23b. **The rest of the pd-mode text at the site**: `bus_name` and `extern_decl` / `parse_pd_raw_args` take the
    mode (their callers in `build_queue.rs`, `qsim.rs`, `desugar.rs`, `dollsym.rs` and `host.rs` pass it), and
    `build_queue.rs`' `QUEUE_FLUSH_REFUSAL` and `qsim.rs`' `HOST_SEND_SHAPE_REFUSAL` / `PARAM_SEND_SHAPE_REFUSAL`
    raises pick a `*_PD` constant; then the rewording, its 5 calls and its fragment table are deleted.

**Step 23b, built.** `msg.rs` `bus_name_in`, `params.rs` `qbus_name_in` and `extern_decl_in` (with
`parse_pd_raw_args`) take a `pd` flag and give the pd modes' words when it is set: the numeric bus name (its reason
`PD_NUMERIC_BUS_WHY`, shared with the numeric extern name), the extern declaration's numeric type, `@raw` / `@owl`
value, non-numeric and non-finite range values, two-valued attribute and Python-float word (`PARAM_PY_FLOAT_PD_WHY`).
The callers that return the refusal pass the mode (`build_queue.rs`' bus map and receive check, `plan.rs`'
`bmc_buses` and `bmc_recv_refusal`, `params.rs` `host_params`); the callers that drop the error keep the mode-free
`bus_name` / `qbus_name` / `extern_decl`, whose words are hvcc mode's, so `desugar.rs`, `dollsym.rs` and `host.rs`
are unchanged. `QUEUE_FLUSH_REFUSAL_PD`, `HOST_SEND_SHAPE_REFUSAL_PD` and `PARAM_SEND_SHAPE_REFUSAL_PD` are picked at
their raises (`build_queue.rs`, `qsim.rs`), and `SYMBOL_HASH_ARG_REFUSAL_PD` at `expand.rs`' `symbol` arm and
`prims.rs` `hash_refusal`, whose `sim.rs` callers pass the mode. Deleted: the front end's rewording of a finished
text, its fragment table and span helper, their 5 calls (`build.rs`' `front_end_passes` and `with_gui_host`, which
lost its `pd` argument, and `signal.rs`' three `dev` reports), the control plan's rewording and its 3 calls, and
`params.rs`' rewording of an extern declaration's text. Each id and code is unchanged.

Check: a build that kept both old rewordings and panicked where either would still change a text (at the 5 codegen
calls and the 3 `plan.rs` calls, in every mode) compiled every `tests/patches` patch (9,141) in hvcc, libpd and pdlang
mode against the base build, `27423 compiles, 0 differing, 0 panicking`, and passed every unit test (4,403); the
final debug build the same, `0 differing, 0 panicking`, with no route changed; the 1,641 rows with a `refused` check,
1,648 passed, 0 failed; the release irdiff base vs branch, `differing=0` and `stderr-only=0` in each mode (hvcc 4,811
comparisons, libpd 6,241, pdlang 6,201).
24a. **Every code set where it is raised**: the check step 24 starts from, `assign` panicking in a debug build on a
    refusal with no code set whose text reads as any code but `refused`, run first, and the codes it finds missing
    set at their raises, each the one `classify` gave, so `assign_set`'s own check proves it. Before the step that
    check stopped 776 of the 27,423 compiles of the suite's patches in the three modes, and 18 unit tests.

**Step 24a, built.** Most of the missing codes were set at their raise and lost on the way to the driver:
- `driver/mod.rs`: `refusal` takes a loader refusal's set code (`assign_set`; it read the text alone), so the
  loader's `hvcc-ir-object`, `class-not-lowered` (the pd modes' `pd @hv_obj` box), `bad-connection` and its other
  codes are read; `queue_refusal` keeps the run-time queue's verdict a `Diag` (`queue_verdict_diag`, the verdict of
  `dev queue-diag` with its refusal as raised), so the queue's codes (`queue-class`, `symbol-value`, the class
  check's `hvcc-unknown-class` and `outside-scope` ...) reach the driver.
- `driver/diag.rs`: `message_code` takes the joined `cause`'s code when the message is that cause, and none when the
  cause is only in the text (its code is the joined text's); `field_mismatch` takes a code its text reads as once each
  `node N` is worded `object M` (2.4).
- `control/host.rs` `queue_refuses`: a join's code is its cause's, else the static refusal's, as `classify` reads the
  joined text (`static-schedule`, `queue-class` ...).
- `control/sim.rs` `Sim::send`: a value expansion's refusal rewrapped with its user's box (`(inside ...)`) keeps its
  code (`coded_as`), the code of its raise: `symbol-value`, `static-schedule`, `hvcc-undefined` and
  `runtime-symbol` among them.
- `control/classes.rs` `check_node_class`: the pd modes' text of an excluded or a deferred class, `outside-scope`.
- `expr/boxes.rs` `sig_expr_box` (hvcc mode's `expr~` check) returns a `Diag` with the parser's code (an empty
  expression, `bad-argument`), as `pd_sig_expr_box` does.
- `lower/resolve.rs`: a connected `phasor~` phase-reset inlet, `message-into-signal`; `lower/plans.rs`: the fan-in
  reached through an identity object reduced before it, `hvcc-graph`. Both texts read as their code only as the driver
  prints them (`from object`, `through the identity object`).
- The driver's tests that built a refusal with no code set (`codes_tests.rs`, `queue_cause_tests.rs`, `diag.rs`' own)
  set the code their text reads as, or ask `classify` directly.

- `control/ext.rs`: the descriptor loader's raises, `ext-descriptor` (`parse_descriptor`'s `refuse` and a descriptor
  named for another class set it, the wrap with the file's name in `load_ext_path` keeps it), which three driver tests
  reach (`extpath_tests`) and no suite patch.

The check is built in: `assign` panics in a debug build on a refusal with no code set whose text reads as any code
but `refused`. It passed every unit test (4,403) and compiled every
`tests/patches` patch (9,141) in hvcc, libpd and pdlang mode against the base build, `27423 compiles, 0 differing,
0 panicking`, and the same with `-ferror-limit=0` on both sides, which reaches every refusal of a patch, and the 1,641
rows with a `refused` check, 1,648 passed, 0 failed; this tree's own debug build the same, `0 differing, 0
panicking`; the release irdiff base vs branch, `differing=0` and `stderr-only=0` in each mode (hvcc 4,811 comparisons,
libpd 6,241, pdlang 6,201).

24. **The readers deleted**: a check that every `Diag` left without a code is one `classify` names `refused`, then
    `codes.rs`' `RULES` and `classify`, and `diag.rs`' text reading of 2.4 deleted; `docs/DIAGNOSTICS.md`'s test reads
    `Code`. `docs/ARCHITECTURE.md` 1.6 and its O14 row say what is left (the `node N` to `object M` wording, which is
    printing).

**Step 24, built.** The code reading is deleted; the placement readings are not (step 25):
- `codes.rs`: `RULES`, `Rule` and `classify` deleted, with step 24a's debug check in `assign` and `assign_set`'s
  comparison of the set code with the reading. `assign_set` is folded into `assign(d, set)`: a diagnostic made with a
  generic code (`lowering`, `refused`) takes the code `set` on the refusal its message is read from, `refused`
  (`FALLBACK`) when none is; any other code (`unsupported-class`, `unknown-class`, ...) stays. Its callers are as
  before (`diag.rs` `from_lowering` and `from_lowering_queue`, `mod.rs` `refusal`).
- `diag.rs`: `field_mismatch` checks no `code` (no reading of the text gives one). `driven_by`, the `is driven by`
  read for `unsupported-class`, stays: it places the error at the driving class's box as much as it names it.
- `codes_tests.rs`: the per-rule samples (`each_rules_sample_refusal_is_named_by_its_code`) and the test that
  `Code::ALL` is the rules' codes in rule order (`the_diag_codes_are_the_rules_codes_and_the_fallback`) are deleted:
  with no reading of the text a sample text names no code, and a raise's code reaching the error is what the
  compile tests (`a_refused_compile_ends_its_error_with_the_code_and_json_has_the_same_code`,
  `a_pd_mode_reason_keeps_the_hvcc_mode_code`, ...) and the suite's `refused` checks already pin. The page test reads
  `Code::ALL` with `DRIVER_CODES`; the uniqueness test reads `Code::ALL`. In `queue_cause_tests.rs` the test that a
  code its message reads otherwise panics is deleted with the check, and the others set their codes directly.

Check: every `tests/patches` patch (9,141) compiled in hvcc, libpd and pdlang mode with the base build (step 24a's
debug check in it) and this tree's, debug builds, `27423 compiles, 0 differing, 0 panicking`; 478 patches outside the
suite (the OWL patch library, FascinationMachine, hvcc's `tests/`, an FFT corpus), `1434 compiles, 3 differing, 3
panicking`, the 3 one patch's crash in `lower/eval.rs` (`eval_hip`, a constant `hip~` slot), the same panic on both
sides, differing only in the thread id it prints; release builds the same (`27423 compiles, 0 differing, 0
panicking`; `1434 compiles, 3 differing, 3 panicking`, the same 3). Every unit test passed (4,402, the 3 deleted
tests fewer). Those compiles use the public driver's receive rule, and so did step 24a's check: the release irdiff
base vs branch, whose suite rows build with `--host-receive-all`, gave `differing=0` and `stderr-only=0` in hvcc mode
(4,811 comparisons) but 2 in libpd and pdlang mode, `tests/patches/vanilla/pvan_adc_t.pd`'s `drv` and `arm` builds:
the pd modes' refusal of a connection into `adc~` (`lower/resolve.rs` `resolve_adc`) has no code at its raise, read
as `message-into-signal` by the deleted rules, so it prints `refused` until that raise sets `message-into-signal`.
The base debug build with `--host-receive-all` over the suite's and the outside patches finds no other (its check
panics on that patch alone in the two pd modes, besides the outside patch's crash). With that raise coded, the
irdiff gives `differing=0` and `stderr-only=0` in libpd mode (6,241 comparisons) and pdlang mode (6,201).

25. **The placement readers deleted**: `node` and `class` set at every raise that names a box (the box `lowering_at`
    places a refusal at), `edge` at every `connects to inlet` raise and `cause` at every queue join, then
    `node_numbers` / `class_named` / `captures` as placement, `driven_by` (its class a field), `wants_queue_cause` and
    the `[expr-at ...]` split deleted. Measured at the step 24 base by a debug build that panics where `lowering_at`
    reads the box from the text because `node` / `class` are unset, and where `message_code` reads a queue join from the
    text with `cause` unset: it stopped 1,450 of the 27,423 suite compiles at the first such read (hvcc 1,058, libpd
    196, pdlang 196), 266 text shapes, the most `dac~ (node N) has no connected inlet` (110), `` `*~` (node N) is deleted
    by hvcc `` (103), the `is driven by` texts (about 300 together) and `message edge from msg ... into the signal-only
    object` (about 140). Each compile stops at its first read, so the join reads past it were not counted: the step
    sets those fields first and measures again. In four parts:
    - 25a. `node` and `class` at every codegen raise (`crates/pdlang-codegen/src/lower.rs`, `lower/`) whose text
      starts with its box.
    - 25b. `node` and `class` at the control and front-end raises.
    - 25c. `cause` at every queue join, `edge` at every `connects to inlet` raise and every control `message edge` /
      `signal edge` raise, `driven_by`'s class a field.
    - 25d. The placement readers deleted: `lowering_at`'s head reading, `driven_by`, `connects_to` as placement,
      `queue_cause_first`'s trigger reading, `message_code`'s join reading, the `[expr-at ...]` split where
      `expr_at` is set and `plan.rs`' join tail read from a text with no `cause`. The node-first texts with no class
      (`node N inlet N has K signal connections ...`, `no connection into node N inlet N`) need no field: the
      reading placed none of them. Left: `wants_queue_cause`, the queue cause's box search, the split where
      `expr_at` is unset and `plan.rs`' separator test (built, below).
    - 25e. `wants_queue_cause` from a field (`asks_queue`), the split where `expr_at` is unset deleted (the hvcc
      mode `expr~` raise sets it) and `plan.rs`' separator test a `cause` test. Left: the queue cause's box search
      (built, below).
    - 25f. The queue cause's box from its fields: `edge` at the coupling refusals, `inside` (the user's box a
      library expansion replaced) at the `(inside ...)` sites, the search of the cause's text deleted (built,
      below). Left: the readings that make a text's boxes the user's (`user_segment`).
    - 25g. Which user's box a refusal's leading box is, from its fields: `inside` and `class` in `user_segment`,
      `Diag::inside_any` at `plan.rs`' lift build and `qsim.rs`' frame wrap (built, below). Left: the message box
      of a send made from a `;` part, and a warning's boxes.
    - 25h. The message box of a send made from a `;` part, from fields: `Patch::pd_send_parts` filled by
      `lower_pd_sends`, `Diag::send_parts` set where the refusal leaves the control plan and at the second-writer
      raise, kept by the queue's wrap `coded_as` (built, below). Left: the text reading's deletion, and a
      warning's boxes.
    - 25m. `artefact`'s reading of a neutralised box from a later refusal's text deleted with `node_numbers`, after
      a census showed it never decides alone (built, below). Left: `readers_gone`'s table name, read from the
      `delwrite~` refusal's text.
    - 25n. `readers_gone`'s table name from a field (`Rare::table`, set at `build_unread`'s raise), and a census
      of the driver's remaining text uses (built, below). Left: the four readings the census classes as deciding.
    - 25o. The `dropped-box` filter and `written_receive` read fields: the dropped unknown class carried beside its
      diagnostic and compared with the warning's `class`, and the receive's name a `Warning` field set at the
      `unexposed-receive` raise (built, below). Left: the `arg is not a number` note and a load warning's position.
    - 25p. Part 1: the `arg is not a number` note decided by an `id` set at its raises (built, below). Part 2: a
      load warning's position, a `Warning` field set at `pdtree.rs`' raises (built, below). No deciding reading
      of a text is left; next O16.

**Step 25a, built.** Every codegen raise whose text starts with its box, `` `C` (node N) `` or `C (node N)` (after
a `control: `), sets that box with `Diag::at_node(N, C)`:
- 175 `diag!` raises of the regular form (a literal class, or `{}` with the class an argument, and the node the
  argument of the `(node {})`), each given `.at_node(<node>, <class>)` by a mechanical rewrite, 16 of them then
  given `*` where the node is a reference (`lower/sendrecv.rs`, `unit.rs`, `unit/region.rs`).
- By hand: the wraps that write a box before their cause's text set that box over the cause's (`lower/hv_order.rs`'
  `dac~` order, `lower/sendrecv.rs`' two signal bus reads; `lower/filters.rs`' binop join did already),
  `lower/build.rs`' `dac~` sum order, `lower/resolve.rs`' two `adc~` texts (the incoming connection in both its
  mode wordings, the connected outlet past its channels), `lower/sigexpr.rs`' pd-mode `expr~` parse error, and the
  internal texts that start with a box (`lower/resolve.rs`' unplanned `delread~` / `vd~` and missing `send~`, the
  missing `tabsend~` of `lower/build.rs` and `lower/switch.rs`, `lower/unit.rs`' `block~` that is not a region).
- Four codegen tests that compare a whole refusal (`lower/signal/signal_tests.rs`' `adc~` channel tests,
  `lower/vreadseed_tests.rs`) expect its `node` and `class`.

Check: the debug build that panics where `lowering_at` reads the box from the text (step 25's measurement) over every
`tests/patches` patch (9,143) in the three modes stopped 945 of the 27,429 compiles (1,451 at the base), and 927 with
`--host-receive-all` (1,419); no set field disagrees with its text (no `field_mismatch` panic). By raising file, of the
945 (927): codegen 373 (370), control 442 (410), front end 15 (15), and 115 (132) whose text no fragment finds, 94
(111) of them the control class check's `` `outlet~` (node N, in a sub-patch) `` texts (`control/classes.rs`) and 5
`` `expr~` `` / `` `fexpr~` `` empty expressions of the front end's `expr/boxes.rs`. The codegen 373 (370) are texts
that do not start with a box, left:
- the `is driven by` texts, 348 (343), 22 driving classes: `driven_by` places them at the driving class's box, to
  set when its class is a field (25c);
- `node N inlet N has K signal connections and one comes from `*~ 0` (node M) ...` (`lower/resolve.rs`, 13) and
  `node N inlet N has K signal connections: a signal fan-in into a signal -> control object ...` (`lower/build.rs`,
  3), and `no connection into node N inlet N` (`lower/resolve.rs`, 3 (5)): a node with no class;
- `message edge from `C` (node N) into `D` (node M) inlet K: ...` (`lower/resolve.rs`, `lower/unit/ext.rs`, 6):
  placed at the source box, its class read as the words before it.

`lowering_at` reads such a text's first `node N` and the words before ` (node`; `field_mismatch` compares a set field
with the box the text starts with only, so these are set with their placement when the reading is deleted (25d).

The same compiles with the base and this tree's builds, exit code and whole stderr compared: debug builds `27429
compiles, 0 differing, 0 panicking` with the public driver's receive rule and with `--host-receive-all`, release
builds the same; 478 patches outside the suite (the OWL patch library, FascinationMachine, hvcc's `tests/`, an FFT
corpus), debug builds, `1434 compiles, 0 differing, 0 panicking` under each receive rule. The release irdiff base vs
branch gives `differing=0` and `stderr-only=0` in hvcc mode (4,811 comparisons), libpd mode (6,243) and pdlang mode
(6,203). Every unit test passed (4,405).

**Step 25b, built.** Every control and front-end raise whose text starts with its box, `` `C` (node N) `` or
`C (node N)` (after a `control: `), that a suite patch reaches sets that box with `Diag::at_node(N, C)`:
- 20 `diag!` raises of the regular form (`control/build_queue.rs`, `desugar.rs`, `desugar/canvasmeth.rs`, `plan.rs`,
  `prims.rs`, `qsim.rs`, `samplerate.rs`, `sim.rs`, the front end's `expr/boxes.rs`), by the same mechanical rewrite
  as step 25a; `cerr` and the other helpers set it already (step 21).
- By hand, the wraps that add after a box's text, which made a new `Diag` and so dropped the box: the value
  expansion's `(inside `X`, node M)` note (`sim.rs`, `boxed_as` in `params.rs` keeps the wrapped refusal's box) and
  the run-time queue's (`qsim.rs` `box_err`, also its user box of a library expansion), and the queue's loop heads
  (`qsim.rs` `loop_head`, now a `Diag` its two loop refusals wrap); the `table` texts of `prims.rs` `table_defs`
  (their head a `control: `table` (node N)` string), and the init order texts of `plan.rs` and `build_queue.rs`
  (`r __hv_init` the class of a user receive).
- The sub-patch port texts of `control/classes.rs`, `` `outlet~` (node N, in a sub-patch): ... ``: `lowering_at`
  places them at `N` under the words before ` (node`, but `head_ref` reads no class there (no `)` after the
  digits), so the driver's field check reads that form too (`sub_patch_head`, the check only).

Check: the debug build that panics where `lowering_at` reads the box from the text (step 25's measurement) over every
`tests/patches` patch (9,145) in the three modes stopped 624 of the 27,435 compiles (945 at the base), and 591 with
`--host-receive-all` (927); no set field disagrees with its text (no `field_mismatch` panic). By raising file, of the
624 (591): codegen 369 (366), the texts step 25a left; control 244 (214), every one a `message edge` / `signal edge`
text (203 (189) `message edge from ...` and 36 (20) `signal edge from ...` of `control/plan.rs`, one of
`control/timed.rs`, 4 whose words `plan.rs` and `lower/` both hold): placed at the source box, its class read as the
words before it, to set with the edge in step 25c / 25d; front end 11 (11), `pdparse.rs` `check_nonfinite_args`'
`` `C` (node N) creation argument K is the text `inf` `` (all 11 in hvcc mode), which returns a `String` its one
caller, `lower/build.rs`, makes a `Diag` of, so its box is set when that function returns a `Diag`. No control or
front-end text that starts with its box is left among them.

The same compiles with the base and this tree's builds, exit code and whole stderr compared: debug builds `27435
compiles, 0 differing, 0 panicking` with the public driver's receive rule and with `--host-receive-all`, release
builds the same; the 478 patches outside the suite, debug builds, `1434 compiles, 0 differing, 0 panicking` under
each receive rule (one compile timed out under load and compared equal run again alone). The release irdiff base vs
branch gives `differing=0` and `stderr-only=0` in hvcc mode (4,811 comparisons), libpd mode (6,247) and pdlang mode
(6,207). Every unit test passed (4,409).

**Step 25c, built.** The fields the step 25b census left read from the text:
- `edge` at the nine `message edge from ...` / `signal edge from ...` raises of `control/plan.rs`
  (`bmc_classify_edge`; `control/timed.rs` raises none), made from the parsed connection
  (`From<&pdparse::Edge>`, which `lower/build.rs`' two `connects to inlet` raises, whose `edge` was set already,
  now use too). Such a text starts with no box, so its `node` and `class` stay unset. The driver prints a
  refusal whose `edge` is set, whose code is not `bad-connection` and whose `node` is unset at no box, as its text
  reading did (the words before ` (node` named no class); only a `bad-connection` refusal's `edge` places it at
  its `#X connect` record. `Diag::joined` keeps `edge` with `node` and `class`.
- `class` with no `node` (`Diag::about_class`) at `lower/resolve.rs`' `is driven by `X`` raise: the driving class,
  which the driver takes for the class it names and places the error at (the class's first box, as before). The
  driver checks the `is driven by` class before the box the text starts with, as it always took it first.
- `pdparse.rs` `check_nonfinite_args` returns a `Diag` with its box (`` `C` (node N) creation argument K is the
  text `inf` ``).
- The field check reads the edge texts' source, destination and inlet (`edge_from`) and, for a `class` set with no
  `node`, the `is driven by` class.
- `cause`: no queue join reaches the driver with `cause` unset (0 in the census); `control/plan.rs`' join tail
  already takes the innermost `cause` where set.

Check: step 25's debug build, with a further panic where `lowering_at` reads an `is driven by` class from the text
(the branch reads it before the head, so the head panic no longer counts it), over every `tests/patches` patch
(9,150) in the three modes stopped 47 of the 27,450 compiles (624 at the base), and 47 with `--host-receive-all`
(591); 0 `cause` reads and no `field_mismatch` panic. Left: 29 (30) node-first texts with no class (`no connection
into node N inlet N` 13 (14), `node N inlet N has K signal connections and one comes from `*~ 0` ...` 13 (13), `...
a signal fan-in into a signal -> control object ...` 3 (3)), more than at the base as compiles stopped earlier now
reach later refusals; `lower/unit/ext.rs`' three edge raises, which set no `edge` then, 2 (2); and `lower/filters.rs`'
`NO_SIGNAL_ON_INLET` wrap of an `is driven by` text, which set its own box over the driving class, 16 (15). Both
sites are now set (an `edge` at the three raises; the wrap keeps a set driving class), and the same census stops
29 (30), the node-first texts alone. The same compiles with the base and this tree's builds, exit code and whole
stderr compared: debug builds `27450 compiles, 0 differing, 0 panicking` with the public driver's receive rule and
with `--host-receive-all`, release builds the same; the 478 patches outside the suite, debug builds, `1434
compiles, 0 differing, 0 panicking` under each receive rule. The release irdiff base vs branch gives `differing=0`
and `same-errlist=0` in hvcc mode (4,811 comparisons), libpd mode (6,249) and pdlang mode (6,209). Every unit
test passed (4,416, two of them new: an edge refusal at no box, a driving class set with no box).

**Step 25d, built.** The driver places a lowering refusal from its fields alone (`crates/pdlang-driver/src/driver/
diag.rs`):
- `lowering_at` takes the driving class from `class` with no `node`, a flat patch's bad connection from `edge`
  and the box from `node` and `class`; a refusal with none is printed at no box (`unplaced`). Deleted: the head
  reading (the first `node N` and the words before ` (node`), `driven_by` and `connects_to`.
- `queue_cause_first` takes the static refusal's box from `node` and `class`, else from the source of its `edge`
  (a `signal edge from ...` refusal sets no `node`); with neither, the cause is not put first. Deleted: its
  reading of the trigger's first `node N` and class.
- `queue_at` splits a joined text only when `cause` is set, the cause being the field's text; a text with the
  separator and no `cause` is not split. `message_code` takes a join from `cause` alone. In `control/plan.rs`
  the queue's cause is the innermost `cause`, else the refusal itself: the tail read after the separator is gone.
- The `expr` caret: the control `expr` refusals (`control/ctlexpr.rs`) set `expr_at` (`ExprError::loc`), and the
  driver takes the caret from `expr_at` and drops the marker its text was rendered with
  (`expr::without_expr_at`). The text's marker is read only where `expr_at` is unset.
- `field_mismatch` checks `expr_at` against the marker, a refusal's `severity` and its `cause`'s own fields; the
  comparisons of `node`, `class`, `edge` and the `cause` text with the text's reading are dropped with the
  readings (`head_ref`, `sub_patch_head`, `edge_from`).

Left, a reading of the text: the box a queue cause names (`queue_cause_first`'s search of the cause's text,
`node_numbers(cause)`, for its first placed box of another node, which reads a library expansion's node, the
message box of a `;` send and a box after other words). It is reached in 540 of the suite's compiles (922 with
`--host-receive-all`), and the cause's own `node` is that box in 456 of them (692); step 25f places it from fields.
Step 25e takes the three other
readings this step left: whether to ask the queue for its cause, the `[expr-at ...]` split where `expr_at` is unset
and `plan.rs`' test that a static refusal already joins a cause.

Check: step 25's debug build, with a line printed where each of these readers reads the text with its field
unset, over every `tests/patches` patch (9,157) in the three modes at the commit before the deletion (the
`expr_at` fields set): the head reading 29 of the 27,471 compiles (30 with `--host-receive-all`), the same
node-first texts as step 25c's, of which the reading placed 0; the `is driven by`, `connects to inlet`, join
and cause readings 0; the trigger reading 39 (20), `signal edge from ...` texts each placed at its source box,
which its `edge` gives; the marker where `expr_at` is unset 4 (4), all of them the `expr~` text of
`expr/boxes.rs` (38 (38) before the control `expr` refusals set it); no panic. The same compiles with the base
and this tree's builds, exit code and whole stderr compared: debug builds `27471 compiles, 0 differing, 0
panicking` with the public driver's receive rule, with `--host-receive-all` and with `-ferror-limit=0`, release
builds the same under each receive rule; the 478 patches outside the suite, debug builds, `1434 compiles, 0
differing, 0 panicking` under each receive rule (one compile timed out under load and compared equal run again
alone). The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,811
comparisons), libpd mode (6,249) and pdlang mode (6,209). Every unit test passed (4,414: two deleted, the field
check's node / class / edge mismatch test and its sub-patch port reading test).

**Step 25e, built.** Three of the readings step 25d left are fields set where the refusal is raised:
- Whether to ask the run-time queue for a static refusal's cause: `Diag::asks_queue`, set by `control/msg.rs`
  `class_reason_refusal` for the five reasons that say a box is outside the static loadbang schedule (a run-time
  input, a timed object, a table, a control output, control that reads a signal; not for a value computation or a
  GUI atom, whose code is also `static-schedule`) and by `control/plan.rs`' `signal edge from ... into the control
  object ...` raise. `wants_queue_cause` reads `asks_queue` and `cause` alone. Deleted: `OUTSIDE_STATIC` and the
  test of the first line's words.
- The `expr` caret: the `expr~` and `fexpr~` refusals of `expr/boxes.rs` (hvcc mode's `sig_expr_box` and the pd
  modes' `pd_sig_expr_box` and `pd_fexpr_box`) set `expr_at`, as the control `expr` refusals do. Deleted: the
  driver's `[expr-at ...]` split where `expr_at` is unset (`expr_marker` takes `expr_at` alone), so the debug
  field check also names a text that holds the marker with `expr_at` unset.
- `plan.rs`' test that a static refusal already joins a cause before the queue's is joined to it: `e.cause` in
  place of a search of its text for the separator; the separator's import gone from `plan.rs` and its re-export
  from `control.rs` kept for the tests alone.

Check: step 25e's debug build at the commit before the deletion (the fields set), with a line printed at each of
the three readings, over every `tests/patches` patch (9,168) in the three modes, 27,504 compiles, with the public
driver's receive rule (and with `--host-receive-all`): the text test and `asks_queue` disagree in 0 compiles in
either direction, and both ask the queue in 532 (448); a marker with `expr_at` unset 0 (0), read by the driver or
reaching its field check; `plan.rs`' separator test reached in 376 (500) compiles, the text holding the separator
in 0 (2, both with `cause` set: it decides there, so it is a `cause` test, not deleted), the separator and `cause`
disagreeing in 0; the queue cause's box search reached in 540 (922) compiles, the cause's own `node` that box in
456 (692); no panic. The same compiles with the base and this tree's release builds, exit code and whole stderr
compared, `27504 compiles, 0 differing, 0 panicking` under each receive rule; the 478 patches outside the suite,
`1434 compiles, 0 differing, 0 panicking`. The release irdiff base vs branch gives `differing=0` and
`same-errlist=0` in hvcc mode (4,811 comparisons), libpd mode (6,247) and pdlang mode (6,207). Every unit test
passed (4,421, one of them new: a box's class refusal sets `asks_queue` where its reason says it is outside the
static loadbang schedule); a unit test's pd-mode `expr~` refusal holding the marker, which no suite or outside
patch reaches, showed that the pd modes' two raises needed `expr_at` too.

**Step 25f, built.** The run-time queue's cause is placed from its fields (`queue_cause_first`, through
`CauseFields::place` in `crates/pdlang-driver/src/driver/diag.rs`); the search of its text (`node_numbers(cause)`,
the first number whose box is placed under the word before `(node N)`, `named_place`) is deleted. The fields:
- `edge` at the two coupling refusals of `control/params.rs` `coupling_failures` (`a signal -> control edge: ...`,
  `CTL_EDGE_UNDRIVEN`), which name a connection and no box.
- `inside`, the user's box a library expansion replaced (2.1), set by `Diag::inside_of`, which appends the
  `(inside `X`, node M)` note, at the three sites that wrote the note (`control/qsim.rs` `box_err` and the
  queue's frame wrap, `control/sim.rs`' wrap of a synthetic node's own refusal).
- The cause's box is, other than the static refusal's box: its `node` when placed under its `class`; when the texts
  are made boxes of the user's files (the driver's second reading, `user_nodes`), else the `inside` box when placed
  under its class, else the box of another class that took the node's number (as `user_segment` makes the head of
  the cause's text); with no `node`, the first of its `edge`'s source and destination that is placed. The object
  boxes' reading (the boxes the driver acts on, `acting_on`) takes the `node` and `edge` rules and never the
  user's box, as the search found none there. With none of these, the cause is not put first.

Check: a debug build at the commit before the deletion (the fields set), printing at each `queue_cause_first` call
past the trigger's box the search's box and the fields' box, over every `tests/patches` patch (9,179) in the three
modes, 27,537 compiles, with the public driver's receive rule (and with `--host-receive-all`): 3,101 (4,066)
calls in 743 (1,145) compiles, the search placing a box in 1,693 (2,581) of them in 517 (893) compiles; the two
disagree in 0 (0); no panic, the field check of `inside` included. A first rule taking only the source of `edge`
disagreed in 67 calls with `--host-receive-all`, all of them a coupling from a message box, which the object boxes'
reading has no place for: the search took the destination. The `inside` box placed 61 (73) of the causes and
`edge` 10 (290). The same compiles with the base and this tree's release builds, exit code and whole stderr
compared, each object written: `27537 compiles, 0 differing, 0 timeout, 0 panicking` under each receive rule; the
478 patches outside the suite, `1434 compiles, 0 differing, 1 timeout, 0 panicking`, the one a brinkmann FFT
patch's hvcc-mode compile, which ran past 60 s alone too and compared equal with a 600 s limit. The release irdiff
base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,811 comparisons), libpd mode (6,247) and
pdlang mode (6,207). Every unit test passed (4,434, three of them new: each kind of cause placed by its field and
by none unset, through `CauseFields::place` and the driver, and the `inside` field check).

Left, a reading of the text: which user's box the leading box of a text is when it is a node of a library
expansion or a send made from a message box's `;` part (`user_segment`'s `inside_notes`, `remote_part_box` and
`other_class`), for the static refusal's box (`Fields::user`) and for the words printed (step 25g, below).

**Step 25g, built.** `user_segment` (`crates/pdlang-driver/src/driver/diag.rs`) makes a segment's leading box the
user's from a `Lead`: the box the text is about (`node`, `class`) and the user's box the library expansion it is a
node of replaced (`inside`). A refusal's `Lead` is its fields, each segment's those of the refusal or joined cause
whose own text starts there (`portions`: a joined cause's text ends the text it is joined to), so a queue cause's
`(inside ...)` note is read from the cause's `inside`. With the leading reference that box, unplaced or placed
under another class than `class`: the `inside` box when placed (its exact note, ` (inside `X`, node M)`, dropped
from the text), else for an `s` / `msg` box with no place the message box `remote_part_box` reads, else the placed
box under its own class. `node_refs` still finds the reference's span and whether it is backticked: printing, not
which box. `control/plan.rs`' `lift_refused_node` and `control/qsim.rs`' frame wrap ask `Diag::inside_any` (the
innermost `inside` set along the refusal's causes, as the last note of the text was) in place of reading the note.
No field is added: `inside` (step 25f) holds what the note says. Not done, with the reason:
- The message box of a send made from a `;` part (`remote_part_box`, for the leading `s` / `msg` box and a later
  `` `s` `` reference): the new `[s NAME]` box is made by a rewrite that returns only a `Patch` (`control/desugar.rs`
  `lower_pd_sends`; `Node` and `Patch` have no field for the box it came from) and its refusals are raised in
  `control/prims.rs` (the garray method and second-writer texts), so a field needs a `Patch` map of the new boxes
  filled there, read at those raises. Reached by 2 leading and 6 later references, in 3 suite patches, all in the pd
  modes (hvcc mode reached none: `control/plan.rs` maps its `augment_remote` boxes to their message box,
  `seq_origin`, where it names them).
- A warning's boxes: a `Warning` has a `node` and no class or `inside`, and a warning may hold a queue refusal's
  text (`host-unreachable-receive`'s `control: ...` part), so `from_warning` reads its segments' `Lead` from the
  text (`warning_lead`: the class its leading reference names, the last `(inside ...)` note whose box is placed).
  `inside_notes` stays for it and for `field_mismatch`'s `inside` check.

Check: a release build of this tree with the base's text readings beside the field readings, printing each segment
whose text or box the two make differently (and `lift_refused_node`'s and the frame wrap's two answers, into a file
from the control-plan thread), over every `tests/patches` patch (9,207) in the three modes, 27,621 compiles, with
the public driver's receive rule (and with `--host-receive-all`): 0 (0) disagreements, no panic. Reached: the
`inside` box 249 (306) refusal segments and 0 (11) warning segments, the box's own class 59 (67) and 15 (12), the
`;` part's message box 2 (2) leading and 6 (6) later references; `lift_refused_node` 26 (26) calls, 18 (18) with
`inside` set; the frame wrap 1,813 (13,386) own-box refusals, none holding a note. The same compiles with the base
and this tree's release builds, exit code and whole stderr compared, each object written: `27621 compiles, 0
differing, 0 timeout, 0 panicking` under each receive rule; the 478 patches outside the suite, `1434 compiles, 0
differing, 0 timeout, 0 panicking`. The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in
hvcc mode (4,813 comparisons), libpd mode (6,277) and pdlang mode (6,237). Every unit test passed (4,451, five
of them new: the `inside` and `class` fields set and unset, the `;` part's message box with the box set and unset
and a later reference, a joined cause by its own fields, a warning by its words; `inside_any` in the front end's).

Left, a reading of the text: the message box of a send made from a `;` part (step 25h, below) and a warning's
boxes (above; step 25i, below), the other boxes a `block~` refusal names (`mod.rs`).

**Step 25h, built.** The message box of a send made from a `;` part is read from fields. `lower_pd_sends`
(`control/desugar.rs`) lists each node it makes of a message box's `;` parts in `Patch::pd_send_parts` (the
part's `[s NAME]`, one per candidate name of a dollar-symbol receiver, a later part's message box, a host-clickable
box's first part) with the message box it is made of; a `list store`'s new `[s NAME]` is not listed (its `[send
NAME(` box keeps its node). A refusal carries such pairs in `Rare::send_parts` (`Diag::send_part_of`, read by
`Diag::send_parts`; `joined` keeps them, `send_part_box` looks along the causes): `ControlPlan::build` (`control/plan.rs` `with_send_parts`) lists the
box a refusal and each joined cause is about (`node`) when the patch lists it, and `control/prims.rs`' second-writer
raise (`may write it (a second writer, ...`) lists the writer when it is such a send. `user_segment`
(`crates/pdlang-driver/src/driver/diag.rs`) takes every pair of the refusal and its causes (`Lead::parts`) and
makes an unplaced leading box, and an unplaced later `` `s` ``, the placed message box it is listed with; the
leading box's text reading is deleted. A warning lists none (step 25i).

The second-writer refusal reaches the driver through the run-time queue's wrap `coded_as(cerr(n, w.text()), &w)`
(`control/build_queue.rs`, `control/qsim.rs`), which makes a new refusal of the raise's text: `coded_as`
(`control/params.rs`) keeps the cause's code and its `send_parts`, so every later reference of the census below is
read from its field. Not done here: a later `` `s` `` reference with no pair listed still fell back to the message
box `remote_part_box` read from the boxes' text; no suite patch reached it, and step 25i deletes it with
`remote_parts`.

Check: a release build of this tree with the base's `user_segment` beside it, printing each segment whose text or
box the two make differently and each read (the field's or the text's box), over every `tests/patches` patch
(9,213) in the three modes, 27,639 compiles, with the public driver's receive rule (and with `--host-receive-all`):
0 (0) disagreements, no panic. Reached: the leading box from its field 2 (2), from the text 0 (0); a later reference
from the text 6 (6), from a field 0 (0); with `coded_as` keeping the pairs, the leading box 2 (2) and the later
references 6 (6) from their fields, 0 (0) from the text, 0 (0) disagreements. The same compiles with the base and
this tree's release builds, exit code and whole stderr compared, each object written: `27639 compiles, 0 differing,
0 timeout, 0 panicking` under each receive rule; the 478 patches outside the suite, `1434 compiles, 0 differing, 0
timeout, 0 panicking`. The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,813 comparisons), libpd mode (6,283) and pdlang
mode (6,243). Every unit test passed (4,461, four of them new: `lower_pd_sends`' pairs, the second writer's pair,
the leading and later sends by their fields and with none listed, and two patches compiled in both pd modes).
`Diag` stays at its size under clippy's `result_large_err` bound: the pairs share one box with a lexer, tree or
loader diagnostic's position (`Rare`), which no lowering refusal has.

Left, a reading of the text: the fallback for a later `s` reference with no pair listed (above) and a warning's
boxes (step 25i, below), the other boxes a `block~` refusal names (`mod.rs`); then O16 (`docs/ARCHITECTURE.md`).

**Step 25i, built.** A warning's boxes are read from fields. `Warning` (`crates/pdlang-front/src/diag.rs`) has,
beside its `node`, the class its text names that node with (`class`) and, with the node a node of a library
expansion, the user's box the expansion replaced (`inside`). `Warning::of` takes them from a `Diag` (its `node`,
`class` and `inside`, and its text), so the control layer's warnings whose text `cerr` writes are raised as
`Warning::of(NAME, cerr::<Diag>(..))` (24 sites in 10 files, `control/` and `control/desugar/`); `Warning::about`
sets the class where the text is written with `format!` (`control/host.rs`, `plan.rs`, `queue.rs`, `timed.rs`, and
in `lower/` `abi/hostgui.rs`, `build.rs`, `delay.rs`, `hv_order.rs`, `sendrecv.rs`, `sigexpr.rs`, `unit/ext.rs`), and
the `queue-fallback` warning (`control/plan.rs`) takes the static refusal's `class` and `inside`. A load warning,
placed by its `file:line:col`, and a warning about no box keep `Warning::new`, neither field set. `warn::emit` tells
a repeat by name, node and text (`Warning::repeats`), as it did. The driver's `from_warning` makes the first segment
of a warning's text the user's from those fields (`Lead::of_warning`, `warning_nodes`) and places the warning at the
box they give, its class compared with the placed box's (the text's class readings only where none is set);
`warning_lead` is deleted. A later segment, the run-time queue's refusal a `host-unreachable-receive` warning
quotes, is read from its text (`cause_text_lead`): its site, `lower/build.rs`, has that refusal only as the text of
a `no_host_input` entry (`ControlPlan`'s, `control.rs`, and `QueuePlan`'s, filled by `control/build_queue.rs`). A
later `` `s` `` reference with no pair listed keeps its words: `remote_part_box` and `remote_parts` are deleted.

The text reading had taken an `unsent-receive` warning's `inside` from the note of the queue refusal its
parenthesis quotes (`(the run-time control queue refuses this patch: ...)`), a box other than the warning's own;
the field leaves it unset. The receive the warning is about is placed under its own class, so the text and the
box printed are the same.

Check: a release build of this tree with the base's readings beside it (its `from_warning` and `user_segment`,
the `warning_lead` and `remote_part_box` readings), printing each warning whose diagnostic the two make
differently, each segment's lead from the fields and from the text, and each later `` `s` `` reference's message box
by field and by the text, over every `tests/patches` patch (9,217) in the three modes, 27,651 compiles, with the
public driver's receive rule (and with `--host-receive-all`): 0 (0) diagnostics made differently, no panic. Read:
a warning's lead by its fields 6,068 (2,024), by the text 0 (0), the two leads alike in 6,068 (1,918): the other 106
are the `unsent-receive` `inside` above; a quoted queue refusal's segment by its text 0 (44); a later reference's
message box by its field 6 (6), by the text 0 (0). The same compiles with the base and this tree's release builds,
exit code and whole stderr compared, each object written: `27651 compiles, 0 differing, 0 timeout, 0 panicking`
under each receive rule; the 478 patches outside the suite, `1434 compiles, 0 differing, 0 timeout, 0 panicking`.
The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,813 comparisons), libpd
mode (6,287) and pdlang mode (6,247). Every unit test passed (4,470). New unit tests: a warning of a library expansion's node placed at the user's
box from its fields, one with no field set placed by its node and its text's class, the first segment by the
fields and a quoted refusal's by its text, a later `` `s` `` with no pair kept, and `Warning::of` / `about` /
`repeats` in the front end's.

Left, a reading of the text: the queue refusal a `host-unreachable-receive` warning quotes (above; step 25j,
below), the other boxes a `block~` refusal names (`mod.rs`); then O16 (`docs/ARCHITECTURE.md`).

**Step 25j, built.** The run-time queue refusal a `host-unreachable-receive` warning quotes is read from fields. A
`no_host_input` entry (`ControlPlan`'s, `control.rs`; `QueuePlan`'s, `control/queue.rs`) holds its cause as a
`Diag`: `ControlPlan::build` (`control/plan.rs`) the queue's innermost refusal, `build_queue_hosts`
(`control/build_queue.rs`) the refusal of the larger dispatch program, or a `Diag` of no box made of
`split_sent_host`'s reason (`control/host.rs`, the host cap's, no box). `warn_sent_without_host_input`
(`lower/build.rs`) groups the entries by their cause's text, as it did, and gives the warning the cause it quotes
(`Warning::cause`, set by `Warning::quoting`, whose text ends the warning's). The driver makes a segment past the
first the user's from the fields of that refusal, or of a cause it joins, whose own text starts there
(`quoted_lead`, by `segment_lead`'s `portion_at`), and keeps the words of a segment no quoted refusal starts;
`cause_text_lead` is deleted. The warning was given a field rather than made `Warning::of` a joined `Diag`: the
warning's `node` and `class` come from `recv_label`, a node that may be unset with the class set, which a `Diag`'s
`at_node` cannot hold, and `Warning::of`'s other sites pass refusals with no cause, whose warnings keep none.
`Warning` is `PartialEq` and no longer `Eq` (`Diag` is not); nothing compared it as `Eq`.

Check: a release build of this tree with the base's text reading (`cause_text_lead`) beside the field reading,
printing each later segment of a warning (whether a quoted refusal starts it, the two leads, and whether
`user_segment` makes the segment alike with each), over every `tests/patches` patch (9,221) in the three modes,
27,663 compiles: with `--host-receive-all` 44 segments, each read from fields, the two leads alike and the
segment made alike in all 44 (2 of them a queue refusal of no box, the `internal:` dispatch program check); under
the public driver's receive rule none; no panic. The host cap's reason starts with no `control: `, so it is part
of the warning's first segment and never a later one. The same compiles with the base and this tree's release builds, exit code and whole stderr
compared, each object written: `27663 compiles, 0 differing, 0 timeout, 0 panicking` under each receive rule; the
478 patches outside the suite, `1434 compiles, 0 differing, 0 timeout, 0 panicking`. The release irdiff base vs
branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,813 comparisons), libpd mode (6,295) and pdlang
mode (6,255). The unit test of a warning's segments now sets the quoted refusal (made the user's from its fields),
leaves it unset (the words kept) and quotes a refusal of no box (nothing made of its words).

Not done, with the reason: a quoted refusal's `send_parts` are not taken (`quoted_lead` leaves `Lead::parts`
empty, as the text reading did): a message box a later `` `s` `` of the quoted text was made of would be printed
where its words are today, an output change no suite patch was measured for. `from_warning` still reads the class
of a warning with a `node` and no `class` from its words (`class_named`, `captures`); the census of step 25i found
no suite warning reaching it.

Left, a reading of the text: the other boxes a `block~` refusal names (`mod.rs`) and a classless warning's class
(above); then O16 (`docs/ARCHITECTURE.md`).

**Step 25k, built.** The box the every-error listing neutralises for a refusal placed at a `block~` / `switch~` is
read from fields. `Rare::names` lists the boxes a refusal's text names besides its `node`, in the text's order
(`Diag::naming`, read by `Diag::names`; `joined` keeps them). `lower/unit/region.rs` sets it at each refusal of a
`block~` that names another box (`err_naming`: the reblocked canvas's `send~` / `receive~` texts, the class a
region does not take, the resampled `line~`, a transform at a block length that is no power of 2, a box whose
owner canvas is not recorded, a message into a signal object of the region, and below one tick the class that reads
the block length, the transforms, a nested canvas's box, the delay lines and the `tabsend~` beside one);
`sub_tick_transform_refusal` and `nest.rs`' `inlet_refusal` / `delay_refusal` return the boxes their texts name
with them. `neutralise_target` (`mod.rs`) no longer reads the text: for a refusal placed at a `block~` / `switch~`
it neutralises the first placed object box not yet neutralised of the refusal's own `node` and its `names`. The
`node` comes first because a static refusal reported as its run-time queue cause, the queue's refusal of a
`switch~` (hvcc mode, `class `switch~` is not lowered`), is placed at the `switch~` while its own box (an `r`, a
`metro`) is the one the text reading found. Texts placed at a `block~` that name only a box that is no object box
(the message-driven `tabwrite~` coupling's `from node N`) set no field: both readings neutralise the `block~`.

Check: a release build of this tree with the base's text reading (`node_numbers`) beside the field reading,
printing both targets for each refusal placed at a `block~` / `switch~`, over every `tests/patches` patch (9,224)
in the three modes, 27,672 compiles: under the public driver's receive rule 75 such refusals (59 hvcc, 8 libpd, 8
pdlang), with `--host-receive-all` 128 (110, 9, 9); the two targets agree on all of them, no panic, no timeout. Of
the 75, 66 neutralise another box (52 by the refusal's own `node`, 14 by `names`); of the 128, 86 (72 and 14). The
same compiles with the base and this tree's release builds, exit code and whole stderr compared: `27672 compiles,
0 differing, 0 timeout, 0 panicking` under each receive rule; the 478 patches outside the suite, `1434 compiles, 0
differing, 0 timeout, 0 panicking`. The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in
hvcc mode (4,813 comparisons), libpd mode (6,301) and pdlang mode (6,261). Unit tests: the listing of two canvases
below one tick, each refused at its `block~` for the transform it holds, and of one canvas refused at its `block~`
for each of two transforms (neutralising the `block~` would lose the second); and `Diag::naming`'s order, its
duplicates and its join in the front end's.

Not done, with the reason: `artefact` (`mod.rs`) still reads whether a later refusal's text names a neutralised box
(`node_numbers`). It asks this of every refusal, not only of a `block~`'s, and the other raises set no `names`: a
field reading there needs `names` at every raise that names a second box.

Left, a reading of the text: `artefact`'s neutralised boxes (above) and a classless warning's class (step 25j);
then O16 (`docs/ARCHITECTURE.md`).

**Step 25l, built.** The two word readings of the warning path are gone. A warning's segment past its first takes
the lead `segment_lead` gives a refusal's segment, for the refusal the warning quotes (`quoted_lead`): the fields of
that refusal or of a cause it joins whose own text starts there, and the `send_parts` of each (`send_parts_all`),
so a later `` `s` `` of the quoted text made of a `;` part is printed as its message box, as in the refusal's own
diagnostic. `from_warning` places a warning with a node at that node's box when the box is of the warning's class
(`Warning::class`, or the user's box its leading node became) and at no box when no class is set; the fallback to
the word before `(node N)` (`class_named`, deleted) or the text's first backticked word (`captures`) is gone, in the
flat root canvas too. No warning site was changed: every warning with a node already sets its class
(`Warning::about`, `Warning::of`, the `queue-fallback` warning's refusal class, `warn_sent_without_host_input`'s
`recv_label` class, never empty as each group holds an entry).

Check: a release build of this tree printing, for each warning `from_warning` places by a node, whether its class
is set and what the base's word fallback reads, and for each later segment of a warning the parts of the refusal
it quotes and whether the warning's text is made alike without them, over every `tests/patches` patch (9,228) in
the three modes, 27,684 compiles, no panic, no timeout. Under the public driver's receive rule: 6,240 warnings with
a node, each with its class set, none reaching the fallback (6,199 placed by their class; the other 41, a GUI box or
a box the lowering made, have no placed box of their class, and the words name none either), no later segment. With
`--host-receive-all`: 2,028 warnings with a node, each with its class set, none reaching the fallback (1,991 placed);
44 later segments (42 led by a quoted refusal's box, 2 by a refusal of no box), none whose quoted refusal has a
send part, each made alike with and without the parts. The same compiles with the base and this tree's release
builds, exit code and whole stderr compared: `27684 compiles, 0 differing, 0 timeout, 0 panicking` under each
receive rule; the 478 patches outside the suite, `1434 compiles, 0 differing, 0 timeout, 0 panicking`. The release
irdiff base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,813 comparisons), libpd mode (6,305)
and pdlang mode (6,265). Unit tests: a warning quoting a refusal whose later `` `s` `` is a listed `;` part, made
its message box, and the same refusal with no part listed, its words kept; a warning of a box's own class placed at
the box whatever its words, one with no class set placed at no box.

Left, a reading of the text: `artefact`'s neutralised boxes (step 25k: a field reading needs `names` at every
raise that names a second box); then O16 (`docs/ARCHITECTURE.md`).

**Step 25m, built.** The every-error listing's artefact rule (`artefact`, `crates/pdlang-driver/src/driver/mod.rs`)
no longer asks whether a later refusal's text names a neutralised box; that term and `node_numbers` (`diag.rs`)
are deleted, so no raise needs `names` for it. The rule keeps its other terms: an input edge from a neutralised box,
the no-input refusals, a neutralised `block~` / `switch~` above the box, a `delwrite~` whose neutralised readers
read its table, and the trigger check of `more_refusals`. The term could not decide on its own for a box the user
wrote: a neutralised box is dropped from the loaded patch before the lowering (`compile::drop_neutralised`), so no
later raise names it. A later text names its number only when a box the desugaring made took it, as the made boxes
are numbered from the highest node left (`control/desugar.rs`): neutralising the highest node, a `makefilename`
after a `[f]` in a sub-patch, lets the send made of a root message box's `;` part take its number, and the base hid
the `array get`'s own refusal naming that send as its table's writer.

Check: a release build of the base printing, for each later refusal of the listing, whether the rule marks it and
the node numbers its text holds, and, where the text names a neutralised node other than its own, each other term,
the trigger check and the `names` field, over every `tests/patches` patch (9,228) in the three modes, 27,684
compiles, no panic, no timeout. Under the public driver's receive rule 4,312 later refusals (hvcc 3,450, libpd 431,
pdlang 431), 1,219 marked as artefacts, 630 whose text names another node number than its own; with
`--host-receive-all` 4,230 (3,380, 425, 425), 1,284 marked, 748 naming another number; the 478 patches outside the
suite, 1,434 compiles, 1,882 later refusals (790, 546, 546), 280 marked, 373 naming another number. None names a
neutralised node, so the term decided none of them, alone or with another. The same compiles with the base and this
tree's release builds, exit code and whole stderr compared: `27684 compiles, 0 differing, 0 timeout, 0 panicking`
under each receive rule; the 478 patches outside the suite, `1434 compiles, 0 differing, 0 timeout, 0 panicking`.
The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,813 comparisons), libpd
mode (6,305) and pdlang mode (6,265). Unit test: the probe above, its two refusals both reported in the pd modes
(the base reports the first alone).

Left, a reading of the text: `readers_gone`'s table name, read from the `delwrite~` refusal's text (the refusal
sets no field holding it); then O16 (`docs/ARCHITECTURE.md`). Not a reading of the text, and not changed: a made
box that takes a neutralised box's number is placed and worded as that box, so a later refusal placed at it stops
the listing and one naming it prints the neutralised box's place.

**Step 25n, built.** The every-error listing's unread-table term (`readers_gone`,
`crates/pdlang-driver/src/driver/mod.rs`) takes the table from the refusal's `table` field (`Rare::table`,
`Diag::of_table` / `Diag::table`), set at `build_unread`'s raise (`lower/delay.rs`) to the name the plan matched the
readers by, and kept by `Diag::joined`; the text split is deleted. The plan's name is the one the text prints, so
the two differ only where the text cannot be split back into it: a name holding a backquote, which ends the quoted
name early (``[delwrite~ a`b 30]``, its readers all refused, was reported; it is now an artefact). A numeric name
gives no such case: the pd modes refuse a nonzero one and name a `delwrite~ 0`'s line `delwrite~`, the name its
readers' first argument matches and the text prints, hvcc mode refuses every numeric name, and every mode refuses a
`$` name (`delay_args`, `delwrite_args_pd`).

The census of the driver's remaining text uses: every non-test `.text()` and every `contains` / `split` / `find` /
`starts_with` / `ends_with` / `strip_prefix` / `strip_suffix` on a diagnostic's or warning's text in
`crates/pdlang-driver/src` (the other matches read the patch's own source, an option or a list of nodes). A use
*renders* when it only rewrites, splits or copies the words of a text whose diagnostic, box and notes the fields or
the driver's own code chose; it *decides* when it chooses something no field says: what is printed or left out, a
position, a note, a box.

| Use | Where | Class |
|---|---|---|
| a refusal's text made the message, its first line, its later lines notes, its `control: ` prefix dropped | `diag.rs` `lowering_at`, `lowering_first_line`, `unplaced`, `from_warning`; `mod.rs` `loader_refusal` | renders |
| a long message wrapped at spaces | `diag.rs` `chunks` | renders |
| every `node N` rewritten `object M` or made the user's box; a connection's `edge src` / `edge dst` number | `diag.rs` `objects_for_places`, `node_refs`, `user_objects` | renders |
| a joined text split at each `control: ` and at each cause's text, each part given its own refusal's fields | `diag.rs` `user_nodes_by`, `portions`, `portion_at`, `quoted_lead` | renders |
| a segment's leading reference rewritten as the user's box the fields name (`inside`, `send_parts`, the placed box's class), when it is the field's node; whether it is backticked picks the words | `diag.rs` `user_segment`, `other_class` | renders |
| a queue join's text cut at `QUEUE_REFUSES_IT` where `cause` is set; the trigger's head dropped from the note that quotes it | `diag.rs` `queue_at`, `queue_cause_first` | renders |
| the class quoted in the driver's own `unsupported-class` message, copied into the `--ext-path` note the code chooses | `mod.rs` `lowering_diagnostic` | renders |
| the `[expr-at ...]` marker and the `(inside ...)` notes read against the fields, and a panic where they disagree, in a debug build only | `diag.rs` `field_mismatch`, `check_fields`, `inside_notes` | renders (a check: decides nothing in a release build) |
| the unknown classes the class check dropped, and each lowering `dropped-box` warning of such a class left out: since step 25o the class carried beside the check's diagnostic and the warning's `class` field, no text read | `mod.rs` `compile` | fields (decided by them, not by a text) |
| a refusal of an argument that is not a number (its text ending `arg is not a number`): the note naming the box's first argument that is no number; since step 25p the refusal's `ARG_NOT_A_NUMBER` `id` (or its joined cause's), no text read | `diag.rs` `lowering_at` (two sites) | fields (decided by them, not by a text) |
| an `unexposed-receive` warning's receive name: its `--host-receive=` suggestion rewritten with the written `$0` name, or the note on an abstraction instance's `$0`; since step 25o the name the `Warning::receive` field holds, the suggestion's words then replaced in the text (renders) | `diag.rs` `written_receive` | fields (the name); renders (the rewrite) |
| a load warning's `<file>:<line>:<col>: ` head: its file and position; since step 25p part 2 the warning's `Warning::at` field, no text read, the head the field names cut off the message (renders) | `diag.rs` `from_warning` | fields (the place); renders (the message) |

So step 25n is not O14's last: the four deciding readings are left, each because no field carries what it reads
yet. The `dropped-box` filter needs the unknown class as a field of the driver's dropped-class diagnostic and the
warning's `class` compared with it, with a measure that every `dropped-box` warning's text starts with its class
(a filter that took a warning the text test kept would change what is printed); the `arg is not a number` note an
`id` at the lowering's raises of that text; `written_receive` the receive's name as a `Warning` field at the
`unexposed-receive` raise; and a load warning its position as a `Warning` field (`Diag`'s `at` is on refusals only).

Check: the same compiles with the base and this tree's release builds (`errcmp`), exit code and whole stderr
compared, every `tests/patches` patch in the three modes, `27714 compiles, 0 differing, 0 timeout, 0 panicking`
under each receive rule; the 478 patches outside the suite, `1434 compiles, 0 differing, 0 timeout, 0 panicking`.
The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode (4,813 comparisons), libpd
mode (6,321) and pdlang mode (6,281). Unit tests: the backquoted table, its
writer's refusal an artefact (failing on the base, which reports it), and the `table` field of a `delwrite~ 0`
whose reader is named 0.

Left, a reading of the text: the four deciding uses above; then O16 (`docs/ARCHITECTURE.md`).

**Step 25o, built.** Two of the four deciding readings read fields:
- The `dropped-box` filter (`mod.rs` `compile`): `class_diagnostics` returns each diagnostic with its box's class,
  the check keeps it beside each `dropped-unknown-class` warning (`Attempt::dropped_unknown`), and a lowering
  `dropped-box` warning is left out when its `class` field is one of those classes. Its one raise outside tests
  (`control/classes.rs` `dropped_box`, `Warning::of` from a `cerr` `Diag`) sets that field to the class its text
  starts with, so the two tests agree; measured over every `dropped-box` warning the release build's compiles of the
  suite's patches (both receive rules) and the outside patches produce, in the three modes: 309 warnings, each with
  its `class` set and its text starting `` control: `X` ( `` with that class, 120 left out by both tests, none by
  one only.
- `written_receive` (`diag.rs`): the receive's name is `Warning::receive`, set by `Warning::naming_receive` at the
  one `unexposed-receive` raise (`control/host.rs`); `captures`, its one caller's text reading, is deleted. The
  suggestion's words are still found and replaced in the message the driver made (a rendering).

Left, deciding, each until a field carries what it reads: the `arg is not a number` note (`diag.rs` `lowering_at`,
two sites), which needs an `id` at the lowering's raises of that text (`lower/resolve.rs`, `lower/filters.rs`,
`control/msg.rs`, `control/timed.rs`); and a load warning's `<file>:<line>:<col>: ` head (`from_warning`,
`split_file_pos`), which needs the position as a `Warning` field set at the loader's raises (`pdtree.rs`).

Check: errcmp of the base and this tree's release builds, every `tests/patches` patch in the three modes,
`27726 compiles, 0 differing, 0 timeout, 0 panicking` under each receive rule; the 478 patches outside the suite,
`1434 compiles, 0 differing, 0 timeout, 0 panicking`. The release irdiff base vs branch gives `differing=0` and
`same-errlist=0` in hvcc mode (4,813 comparisons), libpd mode (6,323) and pdlang mode (6,283). Unit test: the
`receive` field set by its builder, the text unchanged and a repeat still told by name, node and text
(`crates/pdlang-front/src/diag.rs`).

Left, a reading of the text: the two deciding uses above; then O16 (`docs/ARCHITECTURE.md`).

**Step 25p part 1, built.** The `arg is not a number` note reads a field. Each raise of a text ending so sets its
`id` to `ARG_NOT_A_NUMBER` with `Diag::arg_not_a_number` (`crates/pdlang-front/src/diag.rs`): `bp~`'s two arguments
(`lower/filters.rs` `bp_args`), and in `lower/resolve.rs` `phasor~`'s frequency (three, `resolve_phasor`), `clip~`'s
bounds (`resolve_range`), `lop~`'s and `hip~`'s cutoff (`resolve_simple_filter`), the real and complex filters'
coefficient (`resolve_real_filter`, `resolve_complex_filter`) and `vcf~`'s q (`resolve_vcf`); `delay`'s time
(`control/msg.rs` `del_arg_ms`) and `pipe`'s delay (`control/timed.rs` `pipe_arg_ms`). The driver's `Fields`
carries `not_a_number`, the refusal's own `id`, or, when it joins a cause, its cause's (the text a join ends with,
`ends_not_a_number`), and both `lowering_at` sites add the note by it, the `ends_with` tests deleted. A refusal
made from a text alone (`Diag::from`) gets no note. `biquad~`'s `arg {} is not a number (runtime coefficient lists
...)` does not end so, sets no `id` and gets no note, as before.

Check: over every `lowering_at` call of the count build's compiles (the release build logging, per call, the old
text test and the field) of the suite's patches in the three modes, 56 calls under each receive rule had a text
ending `arg is not a number` (13 patches' refusals of `lop~`, `hip~`, `clip~`, `bp~` and `delay`, each refusal
read twice, against the object boxes and the user's boxes, in each mode that reaches it), each with the field set, none set where the text does not end so; the 478 outside patches' 4,115 calls had
none. errcmp of the base and this tree's release builds, every `tests/patches` patch in the three modes, `27765
compiles, 0 differing, 0 timeout, 0 panicking` under each receive rule; the outside patches, `1434 compiles, 0
differing, 0 timeout, 0 panicking`. The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in
hvcc mode (4,813 comparisons), libpd mode (6,323) and pdlang mode (6,283). Unit tests: the builder sets the `id`
and leaves the text (`crates/pdlang-front/src/diag.rs`); the note follows the field, not the text, and a join takes
its cause's (`crates/pdlang-driver/src/driver/diag.rs`).

Left, deciding: part 2, a load warning's `<file>:<line>:<col>: ` head (`from_warning`, `split_file_pos`), which
needs the position as a `Warning` field set at the loader's raises (`pdtree.rs`); then O16 (`docs/ARCHITECTURE.md`).

**Step 25p part 2, built.** A load warning's place is a field. `Warning::at` (`crates/pdlang-front/src/diag.rs`) is
an `Option<Box<FilePos>>`, the file as the loader read its path, the line and the column (boxed, so a warning
without one grows by a pointer only); `Warning::in_file(name, file, line, col, message)` sets it and makes the text
`<file>:<line>:<col>: <message>`, as each raise wrote it, so the text, `Warning::line` and `repeats` (name, node and
text) are unchanged. The six raises of `pdtree.rs` make their warnings with it: `hv_obj_subpatch_warning`
(`hv-obj-subpatch`), the `dollar-zero-value` push, the per-file loop's `dropped-connection`, `repeated-connection`
and `unknown-record` warnings, and the clone expansion's `clone-run-time-source`. The driver's `from_warning` places
a warning whose `at` is set at that file, line and column, its message `Warning::message` (the text after the head
the field names: a rendering), with the same source line and the sub-patch and abstraction-instance notes
(`record_canvas_note`, `file_instances`) as before; a warning without it is placed by its other fields, whatever
its text starts with. `split_file_pos`, the head's text reading, is deleted.

Check: over every `from_warning` call of the count build's compiles (the release build logging, per call, the
deleted text test, the field, and whether both give the same file, line, column and message) of the suite's
patches in the three modes, 6,720 calls under the default receive rule and 2,420 with `--host-receive-all`; under
each, 392 had a text the old test placed (258 `dropped-connection`, 62 `dollar-zero-value`, 48 `hv-obj-subpatch`,
14 `clone-run-time-source`, 10 `unknown-record`), each with the field set and the same place and message, and none
had the field where the old test did not place it; the 478 outside patches' 609 calls had 54 (50
`dollar-zero-value`, 4 `repeated-connection`), alike, so no lowering text reached the old test in a head's shape.
errcmp of the base and this tree's release builds, every `tests/patches` patch in the three modes, `27801 compiles,
0 differing, 0 timeout, 0 panicking` under each receive rule; the outside patches, `1434 compiles, 0 differing, 0
timeout, 0 panicking`. The release irdiff base vs branch gives `differing=0` and `same-errlist=0` in hvcc mode
(4,813 comparisons), libpd mode (6,323) and pdlang mode (6,283). Unit tests: the builder sets the place and the
headed text, and a repeat is still told by name, node and text (`crates/pdlang-front/src/diag.rs`); a warning is
placed by the field, and a head-shaped text with no field set is not (`crates/pdlang-driver/src/driver/diag.rs`).

No deciding reading of a text is left in the driver (the census above: every use renders or reads fields), so O14's
text readings are done; next O16 (`docs/ARCHITECTURE.md`).

Steps 6-20 may change order where two families' files meet less (each needs only steps 1-5), but each moves only its
own codes. O14's cost is so about 24 changes, not "4+": the type switch is five, the codes fifteen, the other fields
four.
