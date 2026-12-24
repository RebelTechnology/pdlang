# pdlang — DESIGN: the Pd front end (tokenizer, canvas-tree parser, `expr` grammar, migration)

> **Status:** the canvas-tree parser (`crates/pdlang-front/src/pdtree.rs`) is the shipping front end: `main.rs` reads
> every `.pd` through `pdtree::parse_patch_file` in the production profile `Compat::Hvcc` (§2.8). User abstractions are
> LOADED — hvcc's lookup order, `$0` counter and parse-time `$N` resolution, each instance inlined as a sub-canvas and
> flattened through its `inlet` / `outlet` boxes by the control `pd` flattening (`pdtree::load_patch_file`, §2.9), with
> positioned refusals for exactly what is not modelled. The `expr` grammar of Part 3 is built (§3.4-§3.9).
> **Sources:** the hvcc / Pd source lines this design relies on are quoted verbatim with line numbers and cited below as
> `[H6]`, `[P1]` …. Every count below was measured by the design's inventory scripts; anything not measured is marked.

## 0. What the front end has to read (measured)

764 distinct `.pd` files: hvcc `tests/pd/**` (293), every patch the three corpora reference (198 + 120 + 37, incl. `=>`
variants and the `@anchors` strings), hvcc's own abstraction library `pd2hv/libs/**` (142 — an abstraction-loading parser
reads these too) and the OwlProgram / owl-patches `.pd` files (3, from a scratch snapshot, sha256 in
`owl-snapshot.sha256`: the container does not mount those trees). 18 035 records, 115 197 atoms.

| construct | records / atoms | files | rare-class carriers (all, when ≤ 12 files) |
|---|---|---|---|
| `#X obj` / `msg` / `connect` / `text` | 6549 / 1233 / 8639 / 238 | 760 / 360 / 753 / 88 | |
| `#N canvas` (nested: depth 2 / 3) | 1046 | 764 (115 / 3) | depth 3: `libs/pd/poly.pd`, `speed/test-00-fire.pd`, `speed/test-01-fire.pd` |
| `#X restore` (`pd` / `graph` / `@hv_obj` / other) | 282 (55 / 11 / 216 / 0) | 118 | |
| `#X array` / `#A` / `#X coords` | 11 / 10 / 12 | 9 / 6 / 10 | `test-array*`, `test-tabread*`, `test-extern_table`, `test-tabwrite_hv_table`, `libs/pd/until.pd` (coords) |
| `#X declare` (all `-path`; `-lib` 0) | 6 | 5 | `test-declare`, `test-dollar_arg`, `test-float`, `test-loadbang`, `test-route` |
| `#X f N` (box width after a restore) | 1 | 1 | `test-subpatch` |
| `#X floatatom` / `symbolatom` | 6 / 2 | 6 / 2 | `test-float`, `test-gui*`, `control_expr/test-isnan`, … |
| width suffix `, f N` | 47 | 30 | (all 47 unescaped commas in the corpus are width suffixes) |
| escapes `\$` / `\,` / `\;` / `\ ` / `\\` / other | 293 / 70 / 16 / 6 / 0 / 0 | 88 / 31 / 10 / 2 / 0 / 0 | `\ `: `test-extern_table`, `test-tabwrite_hv_table` |
| `$0` in obj args / msg / array name | 62 / 1 / 1 | 8 / 1 / 1 | |
| `$N` in obj args / msg / obj CLASS / restore / text | 66 / 37 / 6 / 54 / 64 | 46 / 30 / 2 / 29 / 47 | class: `libs/pd/poly.pd`, `control/abs/abs_float.pd` |
| UNESCAPED `$1` | 2 | 1 | `clamp-line-probes/herr/e_dollar.pd` (an intended error probe) |
| abstraction refs: local dir / `declare -path` | 306 / 5 | 119 / 5 | hvcc-tests alone: 79 local (`016-osc`, `t_delays*`, `gg_snapshot`, `abs/*`, …) |
| refs that resolve into hvcc `libs/` (`pd`/`.`/`else`) | 2770 / 24 / 1 | 615 / 10 / 1 | hvcc implements `osc~`, `print`, `loadbang`, … as `libs/pd/*.pd` abstractions |
| floats with an exponent | 50 | 31 | |
| `inf` / `nan` TEXT | 7 | 7 | the non-finite-argument refusal rows `ctlbinop/herr/e06`–`e12` |
| records spanning physical lines | 76 | 43 | |
| CRLF files / tabs / non-ASCII / 2 records on one line / double spaces | 2 / 0 / 0 / 0 / 0 | | CRLF: `guerilla/016-osc.pd`, `guerilla/016_delay.pd` |
| `expr` / `expr~` / `fexpr~` boxes | 76 / 79 / 0 | | `expr_inventory.txt`; no `$s`, tables, `$x`/`$y`, `?:`, exponent or hex literals |

## 1. The tokenizer (PROTOTYPED: `crates/pdlang-front/src/pdlex.rs`)

### 1.1 Rules — Pd's, not hvcc's

The tokenizer implements Pd's own `binbuf_text` [P1] plus the dollar / separator view of `binbuf_restore` [P2]:
* **Whitespace** = space, tab, CR, LF (runs collapse). **Unescaped `;` and `,` are atoms of their own** and end the atom
  before them; a `;` ends a record. Records may span physical lines; nothing depends on line structure.
* **Backslash** escapes the next byte, which is kept literally; `\\` is a backslash; an escaped space / tab / newline stays
  inside the atom (`bladie\ @hv_table` is ONE atom `bladie @hv_table`). The backslash itself is fed to the float state
  machine [P1], so any escaped atom is a symbol (`1\.5` is the symbol `1.5`).
* **Float vs symbol** is Pd's 9-state machine: `-? ( D+ (. D*)? | . D+ ) ( [eE] [+-]? D+ )?`. So `1.`, `.5`, `-.5`, `1e5`,
  `1e999` (→ inf, as Pd's `atof`) are floats; `+1`, `1e`, `inf`, `nan`, `Infinity`, `0x10`, `-` are **symbols**. The value
  is the f64 Rust parses from the same text (Pd: `atof` then `t_float`; hvcc: Python `float()`, then `float` in C).
* **Dollars**: a value with `$`+digit is a dollar atom — `Dollar(N)` if it is exactly `$` + digits (fits u32), else
  `DollSym` (`$0-buf`, `$1x`). Files spell them `\$1`; an UNESCAPED `$1` is a file-level dollar Pd expands at load time
  with no arguments → warning `unescaped-dollar`.
* **Message separators**: an atom whose value is exactly `;` / `,` and came from `\;` / `\,` is `EscSemi` / `EscComma` —
  the message-box separators of [P2] ("The symbol ";" goes to a semicolon") and of hvcc's `PdMessageObject` [H20].
* **Width**: a record ending in unescaped `, f N` (N all digits) has Pd's box width, stripped into `Record::width`
  (hvcc `RE_WIDTH = r", f \d+$"` [H1]). Any other unescaped `,` inside a record is kept and warned (`inner-comma`; 0 in the
  corpus).
* **Positions**: every token has (byte offset, 1-based line, 1-based byte column); diagnostics render as clang's
  `file:line:col: error: message`. Codes: `unterminated-record` (error), `dangling-escape` (error),
  `unescaped-dollar`, `empty-record`, `inner-comma`, `long-atom` (warnings). The lexer never panics and never fails.
* `MAXPDSTRING` (1000): Pd silently splits a longer atom; pdlex keeps it whole and warns (`long-atom`; 0 in the corpus).

### 1.2 Where hvcc's own reader differs (pdlang follows Pd, and diagnoses hvcc's divergence)

| hvcc `get_pd_line` / `split_line` [H3] | Pd [P1] | corpus count | pdlang |
|---|---|---|---|
| record ends only at a PHYSICAL line ending in `;` (not `\;`) | any unescaped `;` | 0 lines with 2 records | Pd rule; a later parser warning if a `;` is mid-line |
| splits on ONE space (`(?<!\\)\ `): double spaces give empty tokens; tabs never split | whitespace runs | 0 double spaces, 0 tabs | Pd rule |
| an unterminated last line is silently DROPPED | still evaluated | 0 files | error `unterminated-record` |
| `\$N` substituted by `str.replace(r"\$m", …)` over `set(findall)` — `\$1` is a prefix of `\$10` [H17] | atom-level | 0 atoms carry both `$1` and `$1x` | atom-level substitution (correct) |
| `inf` / `nan` text: `float()` accepts it — as an object CLASS it becomes a `__var` [H12]; as an arg it fails at generation | symbol | 7 (the refusal rows) | symbol; the parser keeps `check_nonfinite_args`' per-position refusal |

### 1.3 Proof (`cargo test --lib -- --ignored corpus_driver`, in the container)

`files=764 records=18035 tokens=133232 (semis=18035) panics=0 py_lex_mismatch=0`: every file tokenizes; records / atoms /
semis / commas equal, per file, an independent Python port of `binbuf_text` (`inventory.py`). Lexical diagnostics: 2, both
`unescaped-dollar` warnings in `clamp-line-probes/herr/e_dollar.pd` (3:22, 4:21) — a deliberately malformed probe (its
corpus-errors row expects pdlang to refuse it). No file is otherwise malformed at the lexical level. Unit tests: 21, one per
token class and per escape (`unit_tests.log`).

## 2. The patch parser: a canvas TREE

### 2.1 Data model

As implemented (`pdtree.rs`; names as in the code):

```text
PdFile   { path, src, reading: Pd | Hvcc (§2.22), records: Vec<Rec>, canvases: Vec<Canvas> (canvases[0] = root, then header order), diags: Vec<Diag> }
Rec      { atoms: Vec<pdlex::Token>, width, start: Pos, end (byte of its `;`), terminated, canvas: Option<CanvasId>,
           role: Header(c) | Restore(c) | UnmatchedRestore | Plain }      (a restore belongs to the PARENT canvas)
Canvas   { header, restore, depth (root 1), parent, kind: Root | Subpatch{name} | HvObj{ty, args} | Graph
           | OtherRestore{word} | Unclosed, records (all it owns, file order), items, connects, arrays{name, size, data: #A},
           declares, coords, widths (#X f), children (restore order) }
Item     { ordinal, rec, pos, x, y, width, kind: Obj{class, args} | Msg | Text | FloatAtom | SymbolAtom | ListBox | Scalar (atoms) | Sub(c) }
Connect  { rec, pos, src, outlet, dst, inlet }                           (ordinals of its own canvas)
```

The tree is built LENIENTLY: malformed nesting / records are positioned `Diag`s (`record-before-canvas`,
`unsupported-chunk`, `bad-record`, `restore-mismatch`, `unclosed-canvas`, `missing-xy`, `bad-connect`, `connect-range`,
`unknown-record`, `unknown-chunk`; warnings `orphan-width`, `orphan-array-data`, and in Pd's reading an `unknown-record` of
a selector the canvas has no method for, §2.22), rendered clang-style by `PdFile::check`,
because the adapter must reproduce `parse_patch` on files pdparse accepts flat. The design sketch below is the target
shape S6 extends (`Abstraction{file, args, dollar_zero}`):

```text
PdFile   { path, canvases: Vec<Canvas> (canvases[0] = root), diags }
Canvas   { header: Record (#N canvas x y w h [name font]), depth (root 1, = hvcc get_depth [H19]), parent: Option<CanvasId>,
           kind: Root | Subpatch{name} | Graph (restore … graph) | HvObj{type, args} (restore … pd @hv_obj T …)
                 | Abstraction{file, args, dollar_zero},
           items: Vec<Item> (ordinal order), connects: Vec<Connect{src, outlet, dst, inlet, pos}>,
           arrays: Vec<Array{name, size, values}>, declares: Vec<Declare>, coords: Option<Record> }
Item     { ordinal, pos (file:line:col of its record), xy, width: Option<u32>,
           kind: Obj{class: Token, args: Vec<Token>} | Msg{atoms} | Text | FloatAtom{atoms} | SymbolAtom{atoms}
                 | Sub(CanvasId) | Empty }
```

### 2.2 The ordinal (node-index) rule — hvcc's, quoted

An `#X connect` names objects by their 0-based ordinal **within their own canvas**. pd2hv advances `pd_obj_counter` on
(quotes `[H6]`, `[H8]`, `[H13]`–`[H16]`): a nested `#N canvas … #X restore` (ONE ordinal in the parent), `#X text`,
`#X obj` (also an empty one and `block~`), `#X floatatom` / `symbolatom`, `#X msg`. It does **not** advance on `#X connect`,
`#X array` (array data), `#X declare`, `#X coords`, `#X f`, `#A`, `#N canvas` itself. An `expr` box with K `\;`-separated
expressions becomes K objects but keeps ONE ordinal, its outlets remapped [H12], [H15] — the tree keeps it as one item.
Unknown `#X <sel>` is an hvcc error ("Don't know how to parse line"), so the tree keeps it as a positioned error.

This is hvcc's reading of the box-index rule; Pd's reading and the one function every path asks are §2.22. `pdparse`
numbers by hvcc's reading too (§2.6 D1).

### 2.3 Abstractions and search paths — hvcc's order, quoted

For `#X obj x y CLASS args…` after `$`-resolution of CLASS and args [H8], pd2hv tries, IN THIS ORDER [H9]–[H12]:
1. **an abstraction** `CLASS.pd` in the directory of the file being parsed (the abstraction's own dir, not the root's),
   then in every declared search path, **last added first** (`reversed(self.search_paths)`, [H4]); `search_paths[0]` is
   the root patch's dir [H5]. Meant to be skipped if that file is already on the call stack ([H19]) — **measured:
   that guard never fires in the pinned hvcc** (`PdGraph.__init__` overwrites `_PdGraph__pd_path` with
   `Path()`); a recursive abstraction (and a wrapper `print.pd` that uses
   `print`) recurses until Python's limit and hvcc reports an error (`recursion_check.py`). `block~` is ignored BEFORE
   this step ([A7]).
2. `libs/pd_converted/CLASS.hv.json`, 3. `libs/heavy_converted/CLASS.hv.json`, 4. `libs/pd/CLASS.pd`, 5. `libs/heavy/CLASS.pd`
   (`pdnam~`: arg made absolute), 6. `libs/else/CLASS.pd`, 7. `libs/cyclone/CLASS.pd`, 8. `libs/CLASS.pd` (sub-dir names
   such as `else/knob`),
9. a built-in class (`__PD_CLASSES`: `expr`, `t`, `s`, `r`, binops, `inlet`, …), 10. a float literal (`__var`),
11. else the error "Don't know how to parse object".

So **a user abstraction shadows every built-in** (a local `osc~.pd` wins). `#X declare` is honoured in the ROOT canvas only,
and only `-path DIR` (relative to the root file's dir; a missing dir is a warning) [H16]; every other flag is a warning.
Measured: 306 local-dir and 5 `declare -path` references; `-lib` / `-stdpath` 0. `floatatom` / `symbolatom` records are the
`libs/pd/floatatom.pd` / `symbolatom.pd` abstractions fed `line[1:]` [H13]. Command-line folders (`-I`, hvcc's `-p`, Pd's `-path`)
per mode: §2.20.

Every step that ends in `graph_from_file` (1, 4–8, and `floatatom` / `symbolatom`) advances hvcc's `$0` counter, nested
library files included; `.hv.json` (2, 3) does not (pdlang counts so in hvcc mode only; libpd and pdlang mode count as
Pd, the root and each user-abstraction instance, §2.9). pdlang rule (as built, §2.9): step 1 exactly as hvcc
(recursion REFUSED, as hvcc fails on it), inlined into the parent rather than kept as a `Canvas{kind: Abstraction}`; steps 2–10 map to
pdlang's NATIVE object table (pdlang lowers `osc~` / `print` / … itself; it never loads hvcc's `libs/`), with one
constraint: a class hvcc resolves through `libs/` that pdlang does not implement must get the same refusal it gets today.
The parser records which step resolved each class so a diagnostic can say "`foo` resolved to abstraction `abs/foo.pd`
(found via `declare -path abs`)".

### 2.4 `$0` and `$N` — as hvcc does it

* `graph_args = [$0] + obj_args` per FILE instance; `$0` is a counter starting at **1001** (`__DOLLAR_ZERO = 1000`, `+= 1`
  before each `graph_from_file`, [H2] [H5]) — depth-first parse order, root first. A sub-patch inherits its parent's
  `graph_args` (same `$0`) [H6]. **Every library abstraction instance is a `graph_from_file` too** (`f`, `print`,
  `loadbang`, `declare` (a dummy), `metro` = 5 with its nested files …), so a user abstraction's `$0` depends on how
  many library instances precede it. pdlang reproduces the counter exactly (`HVCC_LIB_COST`, measured by
  running hvcc's own parser per class, `gen_libcost.py`; cross-checked against hvcc on every hvcc test that loads an
  abstraction, 8 / 8, `hvcc_dollar0_check.py`): `$0-name` sends / receives become e.g. `1003-name`, and a printed
  `f \$0` shows the number.
* Resolution happens at PARSE time, for the object class, every object arg and array names [H8] [H14]: `\$N` with `N <
  len(graph_args)` → `str(graph_args[N])`; else an `@hv_arg` default (or the "missing required argument" error); else `"0"`
  (root, or a non-root abstraction under `raise_on_failure`) [H17]. Only the BACKSLASH form `\$N` is replaced (an
  unescaped `$1` is found by `RE_DOLLAR` but `replace(r"\$1", …)` does not match it). The substituted text is `str()` of the graph arg:
  `$0` is an int (`1001`), abstraction args are the caller's already-resolved arg STRINGS, so `1.50` stays `1.50`.
* Message boxes are NOT resolved at parse time: `\$` → `$` and the `$N` stays a run-time message dollar; hvcc rejects a
  dollar embedded in a longer atom ("Heavy does not yet support message concatenation", [H20]).
* `#X restore … pd @hv_obj T args`: args resolved with `raise_on_failure=False` (unresolved → None = "use default") [H7].
* pdlang substitutes per ATOM (a `Dollar(N)` token, or each `$N` inside a `DollSym`), avoiding hvcc's `$1`/`$10` prefix
  hazard (0 occurrences measured, so no observable divergence today).
* An object box's `$<digit>` with no backslash before it (`[s a$1]`, file text `a$1`: a hand-written file; Pd saves
  `a\$1`). hvcc mode keeps it as written, as hvcc does, and refuses a send / receive name or a `sel` / `select` case
  holding one at its box ("control send / receive name `a$1` (a `$`, backslash or quote in the name) is not
  supported"; hvcc's own build of such a box fails); any other box keeps the text. The pd modes read it as Pd does
  (`resolve_obj_pd`, `crates/pdlang-front/src/pdtree.rs`): Pd evaluates the file's records with no arguments
  (src/m_binbuf.c `binbuf_evalfile`, `binbuf_eval(b, 0, 0, 0)`), in an abstraction too, so a whole `$N` atom is the
  float 0 for N > 0 (with the post `$N: argument number out of range`) and the canvas's `$0` for `$0`; any other atom
  holding a `$N` with N > 0 is kept as written (with the post `<atom>: argument number out of range`) for the box's
  creation, which expands it as it expands the escaped `a\$1`, and one holding only `$0` expands at once to the same
  text. So the atom is the escaped spelling's result (§2.4's `\$N` rule, a mixed `a$1-\$2` both expanded), except that a
  lone `$N` past the arguments stays as written (Pd's name `a$1`, not the escaped form's `0`). pdlang does not make Pd's
  load-time post (the suite's `pdul_*` rows, `tests/cases/dolload.mk`, are `trace-except` with it). An atom that also
  holds another backslash is left as written, and message boxes are unchanged (an unescaped `$1` there stays a
  message-time `$1`, where Pd's load reads it as above).

### 2.5 Replacing `pdparse::parse_patch` without moving any IR

**As built (S3):** the binary's only parse is `pdtree::parse_patch_file(path, text)` = `PdFile::parse` +
`to_patch(PRODUCTION)`; a rejected file returns pdparse's `ParseError` (same record number and text), printed by `main.rs`
as before (`PARSE FAILED: …`, rc 14). There are no `pdlang dev` subcommands; the
control / lower / lib unit tests still call `pdparse::parse_patch` (test-only paths, not the binary). `pdparse.rs`
stays the `Patch` data model; `pdtree`'s `legacy` lowering calls its
`strip_width` / `split_records` (`pub(crate)`) in place of its own byte-identical copies.

Every consumer (`main.rs:138`, `lower`, `control`) reads `pdparse::Patch { nodes, edges, ignored_records, nonfinite_args,
nesting }`. The new front end produces the tree, then an adapter `PdFile::to_patch(Compat)` builds that same `Patch`:
* `Compat::Pdparse` reproduces today's `Patch` bit for bit — including the three defects below, the control `pd`
  flattening (`SUB_BASE * k + local` indices, inlets / outlets x-sorted as [H18], edges re-routed through them), the
  `@hv_obj log2 / log10` collapse, `body` raw tokens for `msg` / `dac~` / `print` / `adc~` (whose
  channel args hvcc parses with the same `int()`, in BOTH front ends, so the equality below holds), and the
  `f64` arg rule.
  Its gate is STRUCTURAL: `to_patch(Compat::Pdparse) == parse_patch()` on all 764 manifest files (the differential driver
  of §1.3 already checks the record / atom half of this on every file), then `--compare-bin` 0 differing.
* `Compat::Hvcc` is the target: hvcc's ordinal rule (§2.2), escaped spaces kept, one ordinal space per canvas.
No IR builder changes in the switch step; the flattening code moves from `pdparse.rs` into the adapter unchanged.

### 2.6 `pdparse` defects found by the differential (D1 / D2 FIXED in the shipping front end by S4, §2.8; D1 fixed in `pdparse.rs` too by the box-index rule, §2.22)

pdparse accepts all 764 files. Of its 758 flat parses, 756 are identical to pdlex's record / atom split under pdparse's own
node rule; its 6 flattened parses have identical node multisets. Every difference:
* **D1 — `#X declare` and `#X f` take an ordinal.** `pdparse` treats them as unrecognised node-creating records; hvcc
  (and Pd) do not [H16]. Every later ordinal in that canvas is off by one, so `#X connect` MIS-WIRES. Measured in
  `test-declare`, `test-dollar_arg` (6 edges past the record), `test-float` (16), `test-loadbang` (1), `test-route` (10) and
  `test-subpatch` (`#X f 25` after its last object: harmless there). E.g. `test-route.pd`'s `#X connect 0 0 5 0`
  (msg `pitch 30` → `route_test`) reads, under pdparse, as declare-record → `declare` object. None of these is a gated
  vector today (all 5 are in the unsupported set), so nothing passes by accident.
* **D2 — escaped spaces split.** `split_whitespace` on raw text cuts `bladie\ @hv_table` into `bladie\` + `@hv_table`
  (`test-extern_table` nodes 9–10, `test-tabwrite_hv_table` nodes 21–22). hvcc keeps one arg `bladie @hv_table` [H3]
  (then splits it on purpose for the `@hv_table` flag [H14]). The only 2 flat differences.
* **D3 — a multi-canvas file that is not flattenable is parsed FLAT**: the sub-canvas's objects take root ordinals and its
  `#X connect` lines are read as root edges. 112 accepted files: 99 in hvcc `libs/`, 13 hvcc tests, **0 in the three
  corpora** (the one nested `corpus-errors` patch is one of the 6 pdparse flattens). Documented as out of scope in
  `pdparse.rs`; measured here so the switch knows its size; no gated row reaches it.
  **Narrowed under `Compat::Hvcc`** by S5 (a `~` box in a sub-canvas, §2.14) **and for a control-only
  sub-patch in a file whose `~` boxes are all in the ROOT canvas (§2.18)**; `Compat::Pdparse` keeps D3 whole (the S2 proof).
  What stays flat under `Compat::Hvcc`: a sub-canvas the flatten rule cannot take (a `pd @hv_obj <type>` other than `log2` /
  `log10` in hvcc's reading, and in Pd's reading one whose canvas holds no box (an object, message, atom box, array,
  scalar or nested canvas; a comment, wire or `#X coords` is none): Pd's reading makes one that holds a box `CanvasKind::Subpatch`, a sub-patch named `@hv_obj` as Pd's
  `canvas_restore` makes it, flattened like any `pd` sub-patch; a restore other than `pd` / `graph`, an unclosed canvas); `#X array` / `#X coords` / `#A`
  below the root and a `graph` restore do not stop it (§2.19). The counts of this paragraph are the `Compat::Pdparse`
  view; the counts under `Compat::Hvcc` are in §2.18 and §2.19.
* Classification (not a defect): 7 `inf` / `nan` / `Infinity` / `NaN` args are `Arg::Num` in pdparse (Rust's `f64` parse)
  and symbols in Pd; `check_nonfinite_args` refuses them where hvcc does, so the end result agrees. Every other
  obj-arg atom classifies identically under both rules (Pd's float set is a subset of Rust's).

### 2.7 S2 as built and measured

* **The adapter** `PdFile::to_patch(Compat::Pdparse)`: the canvas structure (which record opens / closes / belongs to which
  canvas, children in restore order, depths) is the TREE's; each record's CONTENT is pdparse's legacy view of the record's
  raw byte span (`Rec::start..Rec::end`: Rust `trim` / `split_whitespace`, raw escapes kept, pdparse's textual
  `, f N` rule) — that view is what reproduces **D2**; pdparse's ordinal rule (every `#X` but `connect` / `coords` /
  `array` takes one) reproduces **D1**; pdparse's flatten-eligibility rule evaluated per tree canvas (control `pd`
  sub-patches only, `@hv_obj log2 / log10` collapse, else the flat parse over all records) reproduces **D3**. The
  flattening (`flatten_frame`) and the flat record loop are pdparse's code moved unchanged (§2.5), incl. its error texts and
  record numbers (file-level, or frame-local inside a flattened sub-patch). Design change vs §2.5: none in substance; the
  one addition is the raw span per record (`pdlex::Record::end`, the only `pdlex.rs` change), without which D2 cannot be
  reproduced from Pd-rule tokens.
* **Not reproduced, by design, both measured 0 carriers:** an even backslash run before `;` (`\\;`: pdparse keeps the
  record open, Pd ends it), and a record whose `#N canvas` / `#X restore` keyword the two views read differently (an
  escaped keyword byte) — the adapter returns a positioned `ParseError` naming the disagreement instead of guessing.
* **Proof** (`cargo test -p pdlang-front --lib -- --ignored pdtree_corpus`, in the container; portable: no manifest, files found under
  the mounted hvcc root, the worktree's 3 corpora and the working-tree `const TEST_*_PD` anchors — cross-checked against
  `sweep.parse_corpus`: same 342 corpus files, the 40 anchor texts byte-identical): 765 distinct files (hvcc tests 293,
  hvcc libs 142, corpus 199 / corpus-errors 126 / corpus-negative 56 entries), 17 978 records, **0 panics**,
  parse_patch accepts 765; `to_patch == parse_patch` **identical 763 + 2 identical bitwise** (the 2 non-finite `nan` rows,
  where `==` is false because NaN != NaN — parse_patch vs itself too), **different 0**; parse_patch deterministic.
  Carriers: **D1 6** (5 flat: test-declare, test-dollar_arg, test-float, test-loadbang, test-route; +
  test-subpatch flattened), **D2 2** (test-extern_table, test-tabwrite_hv_table), **D3 112** (99 hvcc libs + 13 hvcc tests);
  0 of each in the 3 corpora. The tree itself reports 0 errors on all 765 files (2 `unescaped-dollar` lexer warnings in the
  intended `e_dollar` probe): under the hvcc ordinal rule every connect of every file resolves. A mutant (pdparse's
  `declare` treated as a non-node) is caught: different = 5. OwlProgram: NOT RUN (not mounted).
* **`Compat::Hvcc`:** the same driver also lowers every file under `Compat::Hvcc` and asserts it differs from `Compat::Pdparse` on
  exactly the driver's own D1 + D2 carrier set with no accept / reject change (769 files: 8, as predicted — §2.8); it is
  the `quick`-tier fold (`ci/run.sh` runs `cargo test -p pdlang-front --lib -- --ignored pdtree_corpus`), so S4's carrier set is gated.

### 2.8 S3 + S4 as built and measured

* **S3**: `pdtree::parse_patch_file` + `pdtree::PRODUCTION = Compat::Pdparse`, `main.rs` switched. compare-bin vs a
  debug build of the base: `corpus.txt` 199 patches 2388 identical / 0
  differing / 0 emit errors; `corpus-errors.txt` 128 / 768 / 0 / 0 (diagnostic text compared on every expect-error emit);
  `corpus-negative.txt` 28 / 336 / 0 / 0. `ci/run.sh full` EXIT 0 on the S3 commit.
* **S4 `Compat::Hvcc`**, hvcc's `split_line` + `pd_obj_counter` (quotes
  [Q1]–[Q12]): `#X declare` / `#X f` are non-node records (counted in `ignored_records`, like `#X coords`), in the flat loop
  and in the flattening meta alike; atoms split only on NON-escaped whitespace, then `\ ` → ` ` (`bladie\ @hv_table` →
  one arg `bladie @hv_table`); every other escape stays raw (`\$1`, `\,`), the `, f N` rule, D3's flat parse and the
  control flattening are `Pdparse`'s. **Production**: `PRODUCTION = Compat::Hvcc`.
* **Measured:** compare-bin vs the S3 build 2388/0, 768/0, 336/0 on the 3 corpora; `Compat::Hvcc` differs from
  `Compat::Pdparse` on exactly the 8 D1 / D2 carriers, and its resolved connections are hvcc's own reading
  (`PdParser().graph_from_file`) on all 8.

### 2.9 S6 part 1 as built and measured

**Entry point.** `main.rs` calls `pdtree::load_patch_file(path, text)` (→ `Patch`, or `LoadError::Parse` = rc 14 with
pdparse's text as before, or `LoadError::Refused` = rc 15 with positioned clang-form diagnostics). It first runs
`parse_patch_file` on the ROOT text (a rejected root keeps its exact error), then an `Expander` walks the root's records
in order (hvcc's parse order) with hvcc's state: the `$0` counter (root 1001), `search_paths` (`[0]` = the root file's
dir; a root-canvas `#X declare -path D` of the root file appends `root/D` when it is a directory, AT that record), and the
call stack. Per record (from hvcc's source, quoted verbatim):
* `#X obj x y CLASS args`: class + args `$`-resolved on the RAW atom text (`\$N` → `graph_args[N]`, missing → `0`);
  `block~` ignored; `CLASS.pd` looked up (own dir, then search paths last added first); found → a user-abstraction
  INSTANCE: its file is parsed (tree errors → refused, positioned in that file), `$0 = ++counter`, its records are
  resolved recursively with `[$0] + resolved args` and emitted as a sub-canvas (its `#N canvas` header … `#X restore x y
  pd`) in place of the box. Not found → `counter += HVCC_LIB_COST[class]` (164 hvcc library classes; 0 for programmatic
  classes, float literals and unknown classes) in hvcc mode only: libpd and pdlang mode count `$0` as Pd does, the root
  and each user-abstraction instance only (`src/g_canvas.c` 495-506 at f009fd8d; docs/DESIGN-compat.md "`$0`").
* `#X floatatom / symbolatom`: args resolved, `counter += cost` (hvcc mode). `#X array` names and `@hv_obj` restore args resolved.
  Message boxes and comments untouched (run-time dollars, [A23]).
* The virtual text is parsed again (`PdFile::parse`) and lowered by `Compat::Hvcc`; when an instance was inlined, the
  control `pd` flattening (§2.5, unchanged) MUST apply (`legacy::flattened`), else the patch is refused at the first
  instance — never the D3 flat fallback. So `control.rs` / `lower.rs` see no abstraction: an instance's nodes get
  `SUB_BASE · k + local` indices, its inlets / outlets are ranked by x ([A19]) and removed, edges re-routed, its nesting
  depth = parent + 1 (hvcc `get_depth`, so receiver / loadbang priority is hvcc's, [A21] [A22]).
* A file with no user abstraction and no `$` to resolve returns the `parse_patch_file` Patch itself (byte-identical).

**Refused (positioned, rc 15), because not modelled:** an abstraction the control flattening cannot inline (a signal
object, array, `#X coords` or graph inside it or in a sub-canvas: S5); recursion (hvcc fails on it, measured; vanilla
Pd stops at its object loading depth of 1000, the libpd / pdlang-mode text); an
unresolvable `$N` in an `@hv_obj` restore (hvcc passes `None` = default; Pd posts "argument number out of range" and
uses 0, the libpd / pdlang-mode text); a missing `$N` in a file whose `@hv_arg` defaults are not all root-canvas, optional `int` ones (those take hvcc's
default: the embedded `poly.pd` relies on it); an atom holding both `$1` and `$10` (hvcc's replacement order is a Python set's); a creation argument that is
not one plain atom (space, backslash, `$`, `;`, `,`); a user `NAME.pd` in a search path where NAME is a class an hvcc
library abstraction looks up outside its own dir (it would change that library: the `HVCC_LIB_COST` fall-through list);
a user abstraction after a class whose `$0` cost depends on its args (`pdnam~`). **Ownership hold:** the args of
`delwrite~`, `delread~`, `delread4~`, `vd~` are NOT resolved (`DOLLAR_HELD`), so their pre-S6 `$` refusal stays (row
`herr33_h4_dollar`). `print` is not held (§2.10).

**Measured** (pinned image):
* Targets: test_declare, test_local_search, test_dollar_arg **MATCH all 7 columns + ARM**; test_route (not a named
  target) also MATCHES. test_loadbang / test_top_level_dollar_args / test_variable_args load and resolve but are refused
  by `control.rs` (more than one loadbang; a `symbol 0` value object; control tables) — `control.rs` work.
* Probes p48a (two instances, `$1` 1 / 2, a `$0`-local `s` / `r` each: no cross-talk), p48b (nested instance fed `$2 $1`,
  a symbol arg as a send name, a missing `$4` → 0), p48c (a local `mtof.pd` shadows the built-in), p48d (`declare -path a`
  then `b`: `b` wins; a printed `f \$0` = 1003 = hvcc's counter after a `loadbang`) MATCH all 7 columns + ARM, first run;
  the reversed-golden negative n48 is rejected.
* compare-bin vs a debug build of the base: corpus 2388 / 0, corpus-errors 816 / 0, corpus-negative
  336 / 0 (predicted 0). rc scan over hvcc `tests/pd/**` (293 × 2 emits): 10 changes = 5 files 15 → 0 (test-declare,
  test-dollar_arg, test-local-search, test-route, `abs/load_another.pd` run as a root). `pdtree_corpus` driver: 8 files
  load ≥ 1 abstraction, 9 resolve `$` only, 137 refused by the loader (hvcc's own library files read as roots, and hvcc
  tests whose local abstractions hold signal objects), **0 of each in the 3 corpora**, every other file ==
  `parse_patch_file` (623, mismatch 0). hvcc's own `$0` per instance = pdlang's on all 8 loading files.

### 2.10 The `print` box's args are resolved

**`print` is not `DOLLAR_HELD`.** A `print` box's args are resolved like any `#X obj` arg (hvcc's source: class AND args go through `__resolve_object_args`), so its RAW first token, the
label control.rs reads (`print_label`), is hvcc's: `print a\$0` at the root -> `a1001`, `print a\$1` -> `a0`
(measured by hvcc), and in an abstraction instance `a<its $0>` (probe q49c:
two instances print `a1003` / `a1005`, = hvcc's counter after `loadbang` (+1) and each instance's own `print` (+1)). The
delay-line names stay held (what hvcc names that table: not measured). The probe
`probes/e04c49_print_label_dollar0` MATCHES (`1001-x: bang`).

### 2.11 `#X array` records reach the Patch

An `#X array` + its `#A` rows are records, not nodes (they take no ordinal, `[H6]`), so `Patch::nodes` / `edges`
never hold them. `Patch::arrays: Vec<ArrayDecl>` (`pdparse.rs`) does, filled ONLY by the binary's front end:
`pdtree::parse_patch_file` and `pdtree::load_patch_file` call `array_decls` on the canvas tree they lowered (the
`$`-resolved virtual file when the expander resolved anything, so `\$0-array2` at the root is `1001-array2`, [A16]).
Per array, in FILE order across all canvases: the name atom unescaped (`array1\ @hv_table` -> `array1 @hv_table`, the
D2-fixed reading), the SIZE atom's text, and the value atoms of every `#A` row of that array APPENDED in record order —
pd2hv checks that a row's start index is a number and then IGNORES it, and skips a row any of whose values is not a
number (pd2hv's source) — plus the record's `file:line:col`.
`PdFile::to_patch` (either `Compat`) and `pdparse::parse_patch` leave `arrays` empty, so the S2 proof (`to_patch(Pdparse)
== parse_patch`), the S4 carrier set (`bits_eq` compares nodes / edges / nesting, not `arrays`) and S6's
`load_patch_file == parse_patch_file` on a file that loads nothing (both fill it from the same tree) hold
(driver in `ci/run.sh quick`). An array inside a user abstraction is still refused (the flattening's S5 rule). Unit test
`pdtree::tests::array_records_reach_the_patch`. What the records MEAN (sizes, values, names) is `control::table_defs`
(DESIGN-control-runtime §18).

### 2.12 Array finalize and the GUI atom records

* **`ArrayDecl::finalized`** (`pdtree::array_decls`): pd2hv's `graph_from_canvas` holds ONE `obj_array` per canvas and
  runs `finalize_array` only at that canvas's `#X restore` or when a later `#X array` starts in the same canvas
  (pd2hv's source); the last array of a ROOT canvas (a file's own canvas,
  which has no restore) is never finalized. `array_decls` records exactly that per array (`c.restore.is_some() ||` a
  later array of the canvas); `control::table_defs` applies it (DESIGN-control-runtime §18). Measured: g51d (root
  arrays) MATCH with hvcc agreeing.
* **`ArrayDecl::serial`** (`pdtree::array_decls`): the array's place among the boxes, the number of records before its
  `#X array` record that take a box index (`boxindex::takes_node` under the file's reading), counted over the same
  file `array_decls` reads (the `$`-resolved one with its abstractions inlined). The flattening numbers a box's record
  serial in `Patch::nesting` by the same count, and a flat patch's box index is it too, so the array falls after every
  box above its record and before every box below it, whatever canvas holds it (a graph of several arrays, beside an
  empty sub-patch, nested in sub-patches or an abstraction instance). The C externals' table registry orders a table
  against its readers by it (`control::ext` `CreationOrder`, DESIGN-extrt-tables.md 4). hvcc mode reads `ArrayDecl`
  by name, size and values only. Unit tests: `pdtree/arrayplace_tests.rs`.
* **`#X floatatom` / `#X symbolatom`** stay Placeholder nodes (they take an ordinal, `[H6]`), but carry their atoms
  after `x y` in `Node::body` (`width lower upper label_pos label receive send ...`) in `pdparse::parse_patch` and in the
  pdtree legacy lowering alike (either `Compat`), so the S2 proof and the S4 carrier set are unchanged (driver:
  different=0, S4 = the 8 carriers). pd2hv strips a trailing `, f N` width before splitting [G3] (`strip_width`,
  already). `pdparse::dump` does not print `body`, so the CLI dump is unchanged. The meaning (receive = body[5], send =
  body[6], `-` = none) is `control::desugar_gui` (DESIGN-control-runtime §19).

### 2.13 Signal sub-patches with an `inlet~`

* **Gate.** `pdparse::file_has_sigctl`: only a file with a `snapshot~` / `threshold~` `#X obj` lets a sub-canvas that holds
  `~` objects stay flattenable (not `outlet~`); every other file keeps D3 (a signal sub-patch parsed flat), so no other
  parse changes (unit test `gate_keeps_d3_elsewhere`).
* **Lets.** `inlet` and `inlet~` share ONE x-ordered let sequence (pd2hv `PdGraph.add_object`, quote [L2]).
* **Splice** (`pdparse::splice_child`, used by `pdparse` and `pdtree::legacy` alike, so the S2 proof holds): a plain
  `inlet` is the control `pd` flattening's rule, byte for byte. An `inlet~` [L1 L3]: a SIGNAL edge into the sub-patch's inlet k goes to the
  `inlet~`'s outlet-0 edges; a MESSAGE (from the parent, or into the `inlet~` object itself from inside: test-inlet's
  `test2`) goes to its outlet-1 edges (outlet 1 is always `-->`), in connect order. The `inlet~` node is dropped.
* **Not modelled:** a message into an `inlet~` with NO incident signal whose outlet 0 is wired. A plain reading of
  HIrInlet makes outlet 0 a control outlet then; hvcc was measured NOT to send the message there (probe p53e: only outlet
  1's print fires). The splice keeps the `inlet~` with the edge into it, and the control layer refuses it, positioned
  (corpus-errors r53_08). `outlet~` in a sub-canvas keeps D3.

### 2.14 S5: signal sub-patches (as built and measured)

Quotes: hvcc source quotes [P1]–[V15], kept outside this repository; hvcc's generated C: `hvcc_gen_C.txt`.

* **What hvcc does.** pd2hv gives every canvas its own ordinal counter and the whole sub-canvas ONE ordinal in its parent
  [P1] [P2]; `inlet` + `inlet~` are x-ranked in one list, `outlet` + `outlet~` in another (stable sort) [P5]; only the
  ROOT graph refuses an `inlet~` / `outlet~` [P7]. hv2ir does NOT flatten: a sub-patch stays a `__graph` object [V1] [V9]
  whose inlet buffer IS the parent source's and whose outlet buffer IS the inner source's (a pass-through) [V12];
  `cascade_expansion` folds a fan-in per graph — into a sub-patch inlet in the PARENT, into an `outlet~` in the CHILD
  [V10]; an inlet the parent does not feed loses its inner connections [V7]. **A sub-graph with no signal object** (an
  `inlet~` wired straight to an `outlet~`) is not in its parent's signal order, so its outlet stays hvcc's ZERO buffer
  [V14] (measured).
* **Gate (byte identity by construction).** `pdtree::legacy::nested` keeps the control flattening's rule (§2.13) for every
  file it already flattens or parses flat. ONLY a file that falls back to the flat D3 parse because a SUB-canvas holds a
  `~` box, and is otherwise flattenable, takes S5 — and only under `Compat::Hvcc` (the shipping profile), so
  `Compat::Pdparse` stays `pdparse::parse_patch` (the S2 proof). The `pdtree_corpus` driver asserts Hvcc ≠ Pdparse on
  exactly the D1 + D2 + S5 carriers and that no S5 carrier is in the corpora (measured: 2 S5 carriers, hvcc's
  `speed/test-00-fire.pd` / `test-01-fire.pd`; a static scan of the patches agrees).
* **Splice** (`pdparse::splice_child_s5`): a plain `inlet` / `outlet` is the control flattening's rule; a signal let is KEPT as an
  internal identity node `@let inlet~` / `@let outlet~` (a class no `#X obj` can spell): the parent's edges into / out of
  the box at that let are rewired IN PLACE, so the let's own inlet list is exactly hvcc's (and `InletOrder`'s reduce
  moves stay per graph); `lower::resolve_edge` passes the let's folded fan-in through (no arithmetic). fma fusion
  across a let follows hvcc (a mul into a let fuses only where a cascade add sits there: s62b, 5 fmas = hvcc's). An
  unfed `inlet~` is dropped with its inner edges [V7]. Nested sub-patches flatten bottom-up. The same rule inlines a
  SIGNAL user abstraction (probe p62f MATCH).
* **Refused with the true cause** (`control::check_sig_subpatch`; hvcc ACCEPTS each, measured): the
  ZERO-buffer shapes — a sub-patch with no signal object (`@let outlet~ zero`, r62_01), an `outlet~` with nothing inside
  (r62_02) — a message through a signal let (r62_03), an order-dependent class inside a signal sub-patch (`delwrite~`
  family, `s~` / `r~` / `throw~` / `catch~`, `tab*~`: hvcc runs a sub-graph at its place in the parent's signal order,
  r62_04), a `dac~` inside one in a patch with more than two `dac~`. A ROOT `inlet~` / `outlet~` keeps
  ERROR_NO_TOPLEVEL_SIGNAL_LETS (keyed on nesting depth ≤ 1, so it also covers a flattened file: hvcc's
  `guerilla/parts/filterit_bp.pd` gets that text, hvcc's own verdict for a root patch).
* **Left:** the ZERO-buffer shapes and the order classes above are refused, not lowered; messages through signal lets
  are refused. D3's other cases: §2.18, §2.19.

### 2.15 FascinationMachine patches: graph-on-parent in an abstraction, `$N` classes

Quotes: hvcc source quotes [G1]–[D8], kept outside this repository (the quotes checked against the checkout: stale 0). Census: a static walk + one-box wrappers per abstraction instance shape + the top-level refusals.

* **What hvcc does.** `#X coords` is `pass` in every canvas [G1] (graph-on-parent is display-only); a `#N canvas` inside
  an abstraction FILE is an ordinary sub-canvas sharing that instance's `graph_args` (its `$0`) [C1] [C4]; an object's
  CLASS atom is `$`-resolved like an argument [D1], looked up as an abstraction file first [D2], and a class that
  `float()` accepts becomes `__var float(class)` with the box's other args DROPPED [D3].
* **Built.** (1) `pdtree::Expander::expand`: a `#X coords` record in any canvas of an inlined ABSTRACTION file is
  dropped from the inlined text (`LoadInfo::dropped_coords`); it takes no ordinal, so nothing moves. The ROOT file's own
  records are untouched — a GOP sub-canvas of the user's file keeps its own path (unit test).
  (2) `control.rs`: a number class with extra args (`[3 4]`, `[\$1 junk]` → `-3 junk`) is `__var` of the number, the
  args ignored (static + queue path). `$N` classes and `pd` sub-canvases inside an
  abstraction needed no code: the parse-time `$` resolution (§2.9) already resolves the class atom, and the existing
  flattening handles the depth (probes p65b–d).

### 2.16 FascinationMachine patches: delay lines inside a signal sub-patch in hvcc's per-graph order

hvcc's source quoted verbatim (the quotes checked against the checkout: 23 blocks, stale 0), with a model and its predictions.

* **What hvcc does.** Each GRAPH is ordered on its own [O1]: its LEAVES (no outlet connection inside the graph, [O3]) in
  object-dict order, each preceded by its not-yet-ordered parents depth-first over ALL inlet connections [O2]. A
  sub-canvas / abstraction instance is ONE object of its parent; its body is ordered inside it (stopping at its inlet
  objects) and runs contiguously at its place in the parent [O4]-[O7]. The dict order is pd2hv's ordinal order [D1]-[D4]
  except that reduce appends the replacements of every object that does not reduce to itself at the END [D6]: graphs
  (every `lib/pd` class: delwrite~, vd~, delread~, osc~, lop~, line~, sig~, ...; sub-canvases; abstractions, [K1]) and the
  IR lets [K2] [K3] stay; `dac~` [K4] and the binops `*~ +~ -~ /~ max~ min~ pow~` [K5] [K6] move to the end. Hence at the
  root a delwrite~ (a kept leaf) runs before the dac~ chain (pdlang's historical write-then-read rule), but inside a
  sub-patch an `outlet~` leaf at a lower ordinal than the delwrite~ pulls its vd~ BEFORE the write (vd~ with d = 0 reads
  the previous sample there) [Y3]; delread~ has a 1-sample minimum [Y2].
* **Built.** (1) `Patch::canvases` (pdparse, filled by the S5 branch of `pdtree::legacy::flatten_frame`): per flattened
  sub-canvas id (node index / `SUB_BASE`), its parent id and ordinal. Empty for every other patch (PartialEq-neutral
  for the `pdtree_corpus` driver). (2) `lower::HvGraphs::before(x, y)`: at the lowest common graph of two nodes, the
  items holding them; ancestor -> first; else the first leaf (kept leaves by ordinal, then replaced ones) whose closure
  holds each decides; a tie (same first leaf, unrelated), a leaf of unclassified class on the path, an item sending a
  CONTROL message out of the graph on the path (a spliced `outlet`, whose ordinal is lost) or a never-reached item is
  REFUSED with its cause. (3) `hv_delay_seq`: a topological order of every read / write (each reader vs its writer by
  `before`, every reader in a writer's input chain before it), Kahn with node-index ties; a cycle is refused.
  (4) `DelayPlan::hv_seq` is `Some` only when a delay-family node has nesting depth > 1 (hv mode): the cascaded /
  cross-coupled refusals and the delwrite~ fan-in refusal are lifted there (fan-in is the generic cascade); the
  emission runs the reads (delread~ loads, vd~ memoised evaluation) and writes in `hv_seq` order instead of the
  read-first / writes / read-after phases every other patch takes.
  (5) `control::check_sig_subpatch` does not refuse `delwrite~ delread~ delread4~ vd~` inside a sub-patch
  (`SIGSUB_DELAY_CLASSES`); `s~ r~ send~ receive~ throw~ catch~ tab*~` keep the S5 refusal, and a hv-mode patch that
  also has one of them anywhere is refused (`HV_SEQ_OTHER_ORDER`). (6) `pdtree` resolves `$` in a delay-line object's
  args inside an inlined ABSTRACTION file (`$0-x` = one table per instance, hvcc's rule); the root file keeps the
  `DOLLAR_HELD` hold (rows herr32_e_dollar / herr33_h4_dollar).
* **Left.** `s~` / `r~` (and throw~ / catch~ / tab*~) inside a signal sub-patch: the same `HvGraphs` model applies
  (remap_send_receive adds the `__varwrite~f` to the send's own graph, after its kept objects and before reduce's
  replacements, [D7]) but SendRecvPlan's read kinds are not yet re-derived from it; a delay patch that also has a
  signal send / receive; DFS-connection-order ties; spliced control outlets on a delay path.

### 2.17 FascinationMachine patches: root `#X array` graphs in a patch with a user abstraction

Quotes: hvcc source quotes, kept outside this repository (the quotes checked against the checkout: 30 blocks, stale 0: [A1]-[A8] pd2hv, [B1]-[B7] hv2ir,
[C1]-[C5] the C, [S1]-[S4] a `set NAME`, [F1]-[F6] the corpus).

* **What hvcc does.** A `#N canvas` inside a canvas is a sub-graph, ONE object (one ordinal) of its parent, whatever its
  `#X restore` word (`graph` as `pd`) [A2] [A3]. `#X array NAME SIZE TYPE FLAGS` adds a `table` to the CURRENT graph with
  NO ordinal; TYPE and the save FLAGS are never read [A4]; `#A START v...` rows append [A6]; `#X coords` is `pass` [A5];
  finalize_array runs at the restore / the next array (§2.12) [A1]. The table has scope `public` [A7] and registers UNIQUE
  in the ROOT graph [B2]-[B4], so a `tabread NAME` in any graph (an abstraction) finds it by name [B5] [B6].
* **Built.** (1) `pdtree::is_root_array_graph(f, c)`: a canvas closed by `graph`, child of the root canvas (depth 2), that
  owns only its header, `#X array` records, their `#A` rows and `#X coords` (no item, child canvas or connect; >= 1
  array). (2) `legacy::nested(.., array_graphs)`: with `true` (only from `flattened_with_arrays`, the S6 path) such a
  canvas is a CHILD like a `pd` one (its restore placeholder keeps its ordinal; it flattens to nothing) and its array /
  coords / `#A` records do not make the file unflattenable. `legacy::to_patch` passes `false`: an abstraction-free
  file takes its own path (§2.19). (3) Its tables reach `Patch::arrays` exactly as on the
  flat path (`array_decls` of the `$`-resolved file, §2.11, §2.12).

### 2.18 D3 narrowed: a control-only `pd` sub-patch beside root signal objects

Quotes: BD01-BD09 hvcc, PE01-PE06 pdlang, BC06, BC07, BC10, BC11, BC13.

* **What hvcc does.** Every canvas numbers its own objects from 0 and resolves its own `#X connect` lines; a nested canvas is ONE object of
  its parent [BC10] [BC11] [BC13]. The sub-patch's `inlet` / `outlet` objects (and `inlet~` / `outlet~`) are ranked by x in two sequences,
  and that rank is the inlet / outlet number of the box in the parent [BD01]. A graph's let types come from the let objects [BD02]
  [BD03]; a plain `inlet` that is fed a signal passes the signal type on to the objects behind it [BD04]; an inlet nobody feeds loses its
  inner connections [BD05]. A sub-canvas shares its parent's `$0` [BD07] and its receivers fire by depth [BD08] [BD09].
* **The change** (`pdtree.rs`, `legacy::nested`, 3 lines of code): under `Compat::Hvcc` the third branch of the `s5` decision is `false`
  (the control flattening's splice, `pdparse::splice_child`) instead of `return Ok(None)`. `Compat::Pdparse` keeps the flat parse, so
  `to_patch(Compat::Pdparse) == pdparse::parse_patch` still holds on every file (the S2 proof). What stays flat under `Compat::Hvcc` is
  what [PE03] lists: a sub-canvas holding `#X coords` / `#X array` / `#A`, a `graph` restore, a `pd @hv_obj <type>` other than `log2` /
  `log10` (in Pd's reading only one whose canvas holds no box: §2.6's "What stays flat"), an unclosed canvas. `to_patch` and `flattened_with_arrays` call the same `nested` [PE05] [PE06], so a control-only user
  abstraction beside root signal objects is inlined and flattened as well
  (sweep row `d3c_h01`).
* **Left.** A host-parameter-fed control sub-patch is proven by the plib patches (FmPerc, Kick_Drum, FmDroneDelay), not by a paramvec row.
  The refusal text `FLAT_SUBPATCH_REFUSAL` (`control/params.rs`) can only fire for the exits that stay flat. Patches with the other
  D3 exits are untouched (the scan lists them: `_Lich_Polysequencer`, `_Lich_Randelope`, `_Lich_Melsputter`, `Karl_bird_generator`,
  `Quad_LFO`, `Desktop_Sampler`, `complexoscV2`, `_Lich_TanhOD_Hyperbolic_Tangent_Overdive` and the OWL Heavy-export family whose
  `pd @hv_obj <type>` boxes are hvcc IR objects: 1927, Holdstill, Dustbowl, Grost, SlowCollapse).

### 2.19 D3 narrowed again: `#X coords`, arrays and `graph` canvases at any depth

Quotes: BE01-BE09 hvcc, PF01-PF06 pdlang, BD01 / BD07.

* **What hvcc does.** A `#N canvas` at any depth is ONE object of its parent with one pd ordinal [BE01]; `#X restore` pops the
  sub-graph without reading whether it says `pd` or `graph` [BE02]; an `#X array` in any canvas is a public `table` with no ordinal
  [BE03] [BE06]; `#X coords` (graph on parent) and `#X f` are `pass` [BE04]; `#A` only fills the open table [BE05]; a user abstraction
  is a non-root graph [BE07]; the top-level signal-let error is raised only by the ROOT graph for its own objects [BE08] [BE09].
* **The change** (`pdtree.rs`, `legacy::nested`): under `Compat::Hvcc` a `graph` restore is a child like a `pd` one at any depth, and
  `#X coords` / `#X array` / `#A` never mark a canvas unflattenable; the tables still come from `array_decls`, file-wide.
  `Compat::Pdparse` keeps pdparse's rule (`to_patch(Compat::Pdparse) == pdparse::parse_patch`, the S2 proof). The S6 refusal names
  only what stops the flattening.

### 2.20 Command-line search paths: `-I <dir>` per mode (as built and measured)

`-I <dir>` (driver, `render-emit-*`, `dev`; docs/CLI.md) passes folders, in command-line order, through `compile::Request::include`
to `pdtree::load_patch_file_include`; `load_patch_file*` keep their signatures and pass none. A folder that is not a directory is
dropped first (clang; hvcc `PdParser.py:137-142` `add_absolute_search_directory`: `if search_dir.is_dir(): self.search_paths.append`;
in Pd an open in a missing folder simply fails). With no `-I` every mode's lookup is the one above (§2.3).

**hvcc mode = hvcc's `-p`.** `hvcc/main.py:56` `-p/--search_paths` (`nargs="+"`) -> `pd2hv.py:61-63`: `for p in search_paths:
parser.add_absolute_search_directory(p)` BEFORE `pd_graph = parser.graph_from_file(pd_path)`, whose `if is_root:
self.search_paths.append(file_path.parent)` (`PdParser.py:187-188`) appends the root dir after them. `find_abstraction_path`
(`PdParser.py:151-170`): "check local directory first", then "check search paths in reverse order (last added search path first)".
So a class is looked up in the file's own dir, the root's `declare -path` dirs (last first), the root dir, then the `-I` dirs **last
first**. A `declare -path D` stays relative to the ROOT FILE's dir: `PdParser.py:689-691` builds `pd_search = Path(pd_parent, line[3])`
from the (absolute, `main.py:110`) root path and `add_relative_search_directory` joins it to `search_paths[0]`, which an absolute path
overrides; measured: with `-p i1` and only `i1/dI`, hvcc warns `"dI" is not a valid relative abstraction search path` and cannot
find the class. pdlang: `search = [-I dirs..., root dir]`, declares joined to the root dir.

**libpd / pdlang mode = Pd 0.56-5's global path** (`src/g_canvas.c` / `src/s_path.c` at f009fd8d). Abstractions are found by
`sys_load_lib` -> `canvas_path_iterate(canvas, sys_loadlib_iter, ..)` (`s_loader.c`), whose order is (`g_canvas.c`
`canvas_path_iterate`): "iterate through canvas-local paths" `for (y = x; y; y = y->gl_owner)` each env canvas's `ce_path` (its
`declare -path` list, a relative entry prefixed with that canvas's dir), then "try canvas dir", then "now iterate through the global
paths" `STUFF->st_searchpath` in list order, then the temp and the standard paths. `libpd_add_to_search_path` appends to
`st_searchpath` (`namelist_append`, duplicates dropped). `canvas_path` (a `declare -path D`): absolute or `./` / `../` as is; else
"check if path is a subdir of the canvas-path"; else "check whether the given subdir is in one of the user search-paths" (the first
`s/D/` that exists). pdlang: the `-I` dirs are searched **in order, after** every lookup of §2.3 (`Expander::global`), and a root
`declare -path D` with no `root/D` takes the first `-I` dir holding `D` (measured: libpd prints `g_i1dI`).
A vanilla built-in name is never looked up as a file.

**Measured** (`run_orders.sh`: the pinned hvcc with `-p`, a libpd host calling
`libpd_add_to_search_path` per dir, pdlang `-I` + `-MD`): on `pinc_main` (two `-I` dirs with one name, a class only in `-I`, `-I`
against `declare -path`, against the patch's own dir, a nested lookup, a missing dir) and `pinc_decl`, pdlang's hvcc mode picks
hvcc's file and its pd modes libpd's, in both dir orders.

**Not modelled (pre-existing, unchanged; changing it would move today's output):** Pd searches an env canvas's `declare` dirs BEFORE
its own dir, does NOT search the root's dir from inside an abstraction in another folder (only that abstraction's dir, the declares
up its owner chain and the global path), and honours an abstraction's own `declare -path` (relative to its dir). pdlang's pd modes keep
hvcc's order there. Measured on `pinc_dev` (`i1/pinc_k.pd` holds `[pinc_m]`, in `root3/` and `i2/`): libpd loads `i2/pinc_m.pd`,
pdlang (every mode) loads `root3/pinc_m.pd`; by the same rule pdlang finds a root-dir sibling from such an abstraction without `-I`
too, where Pd would not create the box (from the source; not measured). Adopting Pd's canvas-local order here is deferred: a known gap, revisited when a real input or user report hits
one of these three cases.

### 2.21 A `#X connect` to a missing box, outlet or inlet, or repeated (as built and measured)

**The rule.** `pdtree::bad_connects` checks every `#X connect` of a file, in its own canvas, as vanilla Pd 0.56-5's
`canvas_connect` (`src/g_editor.c`) does: the source and destination ordinal must name a box of the canvas, the outlet must be below the
source's outlet count and the inlet below the destination's inlet count. Pd posts `"<canvas> <src> <out> <dst> <in> (<a>-><b>)
connection failed"`, drops the connection and loads the patch. The counts:
* a vanilla class: the no-argument counts of `crates/pdlang-front/data/vanilla-0.56-5.tsv` (measured in libpd; read with
  `include_str!`, two-word rows such as `list split` keyed by both words), with Pd's argument rules for `trigger` / `t`, `pack`,
  `unpack`, `select` / `sel`, `route`, `dac~`, `adc~`, `send` / `s`, `receive` / `r`, `value` / `v` (`vanilla_ports`), and
  for the MIDI input boxes `notein`, `ctlin`, `pgmin`, `bendin`, `touchin`, `polytouchin` (`midi_in_ports`, `src/x_midi.c`):
  no inlet (`CLASS_NOINLET`), the channel outlet only for channel 0, `ctlin`'s controller-number outlet only with no
  controller number and channel 0; a symbol channel of the five `A_DEFFLOAT` classes (Pd does not create the box) or a `$`
  argument is not modelled;
* a sub-patch (`pd` or `graph`) and a user abstraction (in this mode's lookup, §2.3 / §2.20): its root canvas's `inlet(~)` /
  `outlet(~)` objects; a message box 1 / 1, a comment 0 / 0;
* an atom box (`floatatom`, `symbolatom`, `listbox`), in a file read as Pd reads it (`Reading::Pd`: the pd modes;
  `atom_box_ports`): one inlet only without a receive name and one outlet only without a send name, as `canvas_atom`
  (`src/g_text.c:1183-1194`) makes them. The names are the record's fields 7 and 8 after the keyword, read as
  `gatom_unescapit` does: a missing field, a float or `-` is no name, any other symbol is one (`-x` is the name `x`; Pd
  saves a name starting with `-` with a second `-`); a bare `$N` name (Pd expands it at load) is not modelled. The names
  every later reader sees are Pd's too: in the pd modes the load's `$` resolution reads each atom box's label, receive and
  send field (all three classes) as `gatom_unescapit` then `canvas_realizedollar` do (`src/g_text.c:627-631`,
  `src/g_canvas.c:290-302`): a field without a leading `-` has each `#` (Pd's saved `$` before 0.52) bashed to `$`, then
  every `$0` / `$N` is realised as a box argument's is (the root's `$0` 1001, a sub-patch its owner's, an abstraction
  instance its own and its arguments), and `pdparse::pd_atom_names` then drops the `-` of the others, so `-#0-x` is the
  name `#0-x` (`tests/cases/atomhash.mk`). hvcc keeps an
  atom box's wires whatever its names, so a file read as hvcc reads it gives an atom box no counts and hvcc mode is unchanged
  (`tests/cases/gatomlet.mk` measures the pd modes vs libpd);
* not checked (never a finding): an unknown class (Pd gives a box it cannot create dummy lets), an atom box in hvcc mode, an `@hv_obj` box, an
  empty box, a class whose counts follow arguments in a way not modelled (`expr` family, iemguis, `pipe`, `clone`,
  data-structure fields, `readsf~` / `writesf~`, `snake~`, ...: `PORTS_UNMODELLED`), a `$` class, and a whole file holding a record the
  tree refuses (an `unknown-record` error: in hvcc mode e.g. `#X scalar` or `#X listbox`, in the pd modes a canvas command such as
  `#X bng`): its ordinals may not be Pd's. A selector Pd's canvas has no method for (an `unknown-record` warning) takes no index in
  Pd either: such a file is checked.

**`#X listbox`** (Pd's list box, saved like a `floatatom`; `canvas_atom` of `A_LIST`, `src/g_text.c`) takes a node ordinal and is
an atom box (`ItemKind::ListBox`, its counts those of any atom box above) in the pd modes: `PdFile::parse`. hvcc does not parse the
record: `PdFile::parse_hvcc` (hvcc's root file, hvcc mode's abstractions) keeps the `unknown-record` and leaves the record without an
ordinal, so a later `#X connect` past it is a `connect-range` error there. Pd's own `extra/output~.pd` holds two.

**libpd / pdlang mode = Pd.** The loader (`Expander::expand`, every file: root, sub-patches, each abstraction instance) leaves the
record out of the inlined text and adds one `LoadInfo::warnings` line `pdlang: warning: <file>:<line>:<col>: \`#X connect a b c d\`:
<what is missing>; the connection is dropped, as vanilla Pd drops it ("connection failed")`, which the driver prints. An abstraction's
own `connect-range` diagnostic does not refuse it in these modes.

**hvcc mode = hvcc refuses.** `PdGraph.add_parsed_connection` catches the error and calls `add_error("There was an error while
connecting two objects ...")` (pd2hv), or hv2ir reports `connects to out-of-range let`; either fails the compile (measured on every
probe). The refusals go to `LoadInfo::hvcc_refusals` and
`compile::build` raises them only after the check and the lowering pass, so a patch some other diagnostic refused before keeps that
diagnostic (`dac~ (object 1) has 2 inlet(s) but ...`, every text of the expect-error corpus). An outlet / inlet of an hvcc library
abstraction is checked against hvcc's own file (`libs/pd/<class>.pd`'s lets, the generated `HVCC_LIB_LETS`): hvcc's `list` has 3
outlets and its `tabwrite` 1, so `crates/pdlang-front/testdata/forms-probes/probes/f85_la18.pd` and `tests/patches/hvfctl/hvfctl-f83_tw22.pd` keep compiling, as in hvcc.

**Repeated connects.** A `#X connect` record identical to an earlier one of its canvas (same source, outlet,
destination and inlet; `pdtree::dup_connects`) is refused by Pd: `canvas_connect` finds the pair already connected
(`canvas_isconnected`, a debug-level "io pair already connected"), posts the same "connection failed" line and keeps the first.
libpd / pdlang mode leave the repeat out of the inlined text with one warning `pdlang: warning: <file>:<line>:<col>: \`#X connect a b c
d\` repeats the connection made at line <L> ("io pair already connected"); the repeat is dropped, as vanilla Pd drops it ("connection
failed")`; the warnings of a file (bad and repeated) come in parse order. A repeat of a bad connect is only bad (Pd made no first
connection). Only records read from a file are checked: an edge pdlang makes itself is never a repeat. hvcc mode keeps both, as hvcc
does: `PdGraph.add_parsed_connection` appends both, and hvcc's C sums the signal twice (`__hv_add_f(Bf1, Bf1, ...)`) and sends a
control message twice; pdlang's hvcc mode matches it.

**Measured**: the census over
`tests/corpus/corpus.txt`, the OWL library, FascinationMachine I-V and hvcc's `tests/pd` finds no bad connect (Pd's own "connection
failed" lines there are `@hv_obj` boxes) and one repeated pair (quadsine's `mmp_delaywavey.pd`, not gated, refused before and after);
the probes render inf dB vs libpd in both pd modes; release irdiff vs the base is identical in hvcc mode and differs in the pd modes only
on probes that hold such a connect (and in `render-emit-*`'s stderr, which prints the warnings).

**Not done.** Pd's posts are not reproduced in pdlang's trace (`tests/tools/plibpd.py`'s CONSOLE drops them in the by-value compare).

### 2.22 Box indices

This section is the specification of a box's index: what `#X connect` names, what the diagnostics' `object N` says, and
what an ABI that names boxes (a host GUI's box table) is defined by. One function implements it:
`pdtree::boxindex::x_record(selector, reading)` (`crates/pdlang-front/src/pdtree/boxindex.rs`); the tree
(`PdFile::parse` / `PdFile::parse_hvcc`), the lowering's flattening (`pdtree.rs` `legacy`), the node places
(`pdtree/places.rs`), `pdparse` and pdlex's differential driver all ask it, and no other counter exists.

**The rule** (Pd 0.56-5, f009fd8d). A `#X` record takes the next index of its canvas, counting from 0, exactly when Pd
creates a box (a gobj) for it. `#X connect` walks the canvas's box list by these indices (`canvas_connect`,
src/g_editor.c:4558). Each canvas, the root and every sub-patch, graph and abstraction instance, numbers its own boxes.

| Record | Index (Pd's reading) | Pd's source (f009fd8d) | hvcc's reading (`PdParser.py` `graph_from_file`) |
|---|---|---|---|
| `#X obj` (an empty box, a box Pd cannot create, a `[declare]` box `#X obj ... declare` too) | yes | src/g_canvas.c:2118 `canvas_obj` | yes |
| `#X msg` | yes | src/g_canvas.c:2120 `canvas_msg` | yes |
| `#X floatatom` | yes | src/g_canvas.c:2122 `canvas_floatatom` | yes |
| `#X listbox` | yes | src/g_canvas.c:2124 `canvas_listbox` | not read (an error) |
| `#X symbolatom` | yes | src/g_canvas.c:2126 `canvas_symbolatom` | yes |
| `#X text` (a comment) | yes | src/g_canvas.c:2128 `glist_text` | yes |
| `#X scalar` | yes | src/g_canvas.c:2132 `glist_scalar` (src/g_scalar.c:311) | not read (an error) |
| `#X restore` (a sub-patch's or graph's box, in its PARENT) | yes | src/g_canvas.c:2112 `canvas_restore` -> `canvas_objfor` | yes (counted at its `#N canvas`: the same place in the parent's order) |
| `#X connect` | no | src/g_canvas.c:2136 | no |
| `#X coords` | no | src/g_canvas.c:2114 `canvas_coords` | no (`pass`) |
| `#X declare` (the canvas's search path) | no | src/g_canvas.c:2201 `canvas_declare` | no |
| `#X f N` (the width of the box before it) | no | src/g_canvas.c:2205 `canvas_f` | no |
| `#X xlabel` / `#X ylabel` (a graph's axis labels) | no | src/g_graph.c:1177 / 1181 | not read (an error) |
| `#X array` (the array's box is its graph's `#X restore`) | no | src/g_graph.c:1183 `_graph_array` | no (a table) |
| `#N canvas` | no | src/g_canvas.c:2109 (`pd_canvasmaker`) | no |
| `#N struct` (a template; Pd saves them before the root canvas) | no, read and ignored | src/g_template.c:679 `template_usetemplate` | ignored by hvcc; pdlang's hvcc mode refuses it (record 1, as before) |
| `#A` (an array's or a `text define`'s data) | no | bound to the array or text created last | no |
| a canvas command that makes a box: `graph`, `bng`, `toggle`, `vslider`, `hslider`, `hdial`, `vdial`, `hradio`, `vradio`, `vumeter`, `mycnv`, `numbox` | Pd would make one (an editor command, at the mouse); pdlang refuses the file | src/g_canvas.c:2129 `glist_glist`, 2140-2160 `canvas_bng` ... `canvas_numbox` | "Don't know how to parse line" |
| another canvas command: `pop` `loadbang` `setbounds` `relocate` `vis` `menu-open` `map` `dirty` `clear` `click` `dsp` `rename`; a graph's `bounds` `goprect` `xticks` `yticks` `menuarray` `sort`; the editor's `mouse` `mouseup` `key` `motion` `menuclose` `cut` `copy` `paste` `paste-replace` `duplicate` `selectall` `deselectall` `reselect` `cycleselect` `undo` `redo` `tidy` `connect_selection` `texteditor` `editmode` `print` `menufont` `font` `zoom` `find` `findagain` `findparent` `done-popup` `donecanvasdialog` `arraydialog` `triggerize` `disconnect`; saving's `write` `read` `mergefile` `savetofile` `saveto` `saved` `menusave` `menusaveas` | Pd runs it as it reads the file (none is a record of a saved file); pdlang refuses the file | src/g_canvas.c 2164-2194, src/g_graph.c 1171-1187, src/g_editor.c 5124-5188, src/g_readwrite.c 894-909 | "Don't know how to parse line" |
| a typed message: a number (`#X 5;`), `bang`, `float`, `symbol`, `list`, `pointer` | the canvas's default handlers (not modelled); pdlang refuses the file | src/m_class.c `pd_defaultbang` ... `pd_defaultlist`; src/m_binbuf.c:767 | "Don't know how to parse line" |
| any other `#X` selector (no canvas method) | no box; Pd posts `error: canvas: no method for '...'` and loads the rest; pdlang ignores it with an `unknown-record` warning | src/m_class.c:300 `pd_defaultanything` | "Don't know how to parse line" |

A scalar whose template does not exist when it is read creates no box (`glist_scalar`: "no such template", an error Pd
posts); the rule counts every `#X scalar`, as a Pd-saved file writes its templates (`#N struct`) first.

**pdlang's readings.** `libpd` and `pdlang` mode read a file as Pd does (`Reading::Pd`); `hvcc` mode as hvcc does
(`Reading::Hvcc`), unchanged: a record hvcc does not read is a tree `unknown-record` and, in the lowering, a placeholder
node that keeps an index so that the refusal names it (hvcc refuses such a file). In the pd modes:
* `#X xlabel` / `#X ylabel` take no index and are ignored (a graph's display);
* `#X scalar` is a box with no inlet or outlet that pdlang does not lower: the tree keeps it (`ItemKind::Scalar`, so a
  connect into it is a bad connection), the lowering keeps its index with a comment's placeholder and drops it as it
  drops a comment;
* `#N struct` is read and ignored anywhere in the file;
* an `#X` selector the canvas has no method for (`XRecord::NoMethod`) takes no index and is ignored, as Pd ignores it: the
  tree's `unknown-record` is a warning, and the loader (`Expander::expand`, every file: root, sub-patches, abstractions)
  adds one `LoadInfo::warnings` line, `pdlang: warning: <file>:<line>:<col>: \`#X bogus\` is ignored, as Pd ignores it
  (Pd: "canvas: no method for 'bogus'", no box)`, which the driver prints as the `unknown-record` warning (docs/CLI.md
  "Warnings"; `-Wno-unknown-record`, `-Werror=unknown-record`). The connect check (§ bad connections above) runs on such
  a file. Pd's own post enters its trace; pdlang posts nothing at run time (`tests/cases/xrecord.mk`: `trace-except`);
* a canvas command or a typed message (`XRecord::Unknown`, the rows above) refuses the file at its record: "record N:
  `#X bng` is not a record pdlang reads (Pd: a canvas command that makes a box here, so the file's box indices would not
  be pdlang's)", or "(Pd: a canvas command it runs as it reads the file, which pdlang does not model)", or "(Pd: a typed
  message to the canvas, which pdlang does not model)"; the tree's `unknown-record` is an error (an abstraction holding
  one is `abstraction-malformed`). No saved file holds one.

**A box's id path.** A box of the root canvas is its index (`7`). A box inside a sub-patch, a graph or an abstraction
instance is the index chain from the root down to it: `7/3` is box 3 of the canvas whose box is box 7 of the root (a
`[pd ...]` or graph's `#X restore`, or the abstraction's `#X obj` box), `7/3/0` box 0 one level further. An abstraction
instance numbers its own boxes from 0 like any canvas, so two instances of one abstraction give the same box the ids
`7/k` and `9/k`, each the instance's own. (The lowering's node index, `k * SUB_BASE + ordinal` of a flattened canvas, is
not this path; `LoadInfo::places` maps a node back to its file, ordinal, canvas chain and instance chain.)

**Validation.** `pdtree::boxindex_tests::boxindex_corpus` (an `#[ignore]`d test) reads every `.pd` under the
directories of `PDLANG_BOXINDEX_DIRS` (`NAME=DIR` or `DIR`, `:`-separated) as Pd does and counts, per canvas, each `#X
connect` endpoint past the canvas's box count or on a box with no inlet or outlet (a comment, a scalar); a file under
`PDLANG_BOXINDEX_EXPECT` may hold such endpoints, any other fails the test:

```sh
ci/container.sh run env PDLANG_BOXINDEX_DIRS="repo=$PWD:pd=<copy of Pd's tree>:..." \
    cargo test -p pdlang-front --lib -- --ignored boxindex_corpus --nocapture
```

The container mounts only the worktree and `$SCRATCH_DIR` (plus the inputs `ci/container.sh` lists): copy the `.pd`
files of the other corpora into scratch first. Measured (2026-12-01, the commit adding this section):

| Corpus | Files | Connections | Invalid endpoints |
|---|---|---|---|
| this repository's `.pd` files | 8321 | 65410 | 8, in 7 files: the 6 deliberate bad-connection probes (`pbh_comment`, `pbcabs_half`, `pbc_box`, `pbc_boxsrc`, `pbc_j165c`, `pbc_sub`) and `crates/pdlang-control/testdata/pdpipe/probes/p1_bang_2slot.pd` (2: it connects its last box, box 7, as box 8; Pd drops both: "connection failed") |
| Pd 0.56-5's tree (`sh tests/tools/pd_src.sh`: 348 in `doc/`, 26 in `extra/`; 571 `#X scalar`, 140 `#X declare`, 49 `#N struct`, 2 `#X xlabel` / `ylabel`) | 377 | 15599 | 0 |
| cyclone + ELSE (`pd-libs`; 588 `#X declare`, 75 `#X f`, 29 `#X scalar`) | 1793 | 94739 | 0 |
| the OWL patch library (`$PDLANG_PLIB_SRC`) | 120 | 15586 | 0 |
| FascinationMachine (`$PDLANG_FM_SRC`) | 30 | 1391 | 0 |

No file of these corpora holds an `#X` selector outside the table. The unit tests (`pdtree/boxindex.rs`,
`pdtree/boxindex_tests.rs`, `pdtree/badconn_tests.rs`) check each record kind in each reading, and the compliance suite's
family `tests/cases/boxindex.mk` renders a graph with an array, coords and axis labels, a scalar with its template, a
`#X declare` and a `[declare]` box, `#X f` after a box and a restore, a list box and nested sub-patches in both pd modes,
audio and trace exact vs libpd.

### 2.23 Depth limits

The flattening, the expansion of abstractions, the DSP-order walk of nested canvases and the signal resolver recurse
once per level, and the code that emits and drops the resolved `Signal` tree recurses over it the same way. Three named
limits refuse a patch past them with one `error:` before any recursion runs out of stack (Pd's own DSP sort,
`pd_canvas_walk` in `lower/delay.rs`, runs on an explicit stack in the same order and has no limit; the pd modes'
walk of nested canvases, `pd_dsp_walk_nested`, gives each signal connection to the deepest canvas holding both its
ends once, so its time grows with the connections, not with them times the depth). A fourth bounds the control
simulation, which runs on its own thread of `CTL_STACK_BYTES` (1 GiB):

| Limit | Value | Bounds | Error (at) |
|---|---|---|---|
| `pdparse::MAX_CANVAS_DEPTH` | 2048 | canvas nesting: the root is depth 1, each `[pd]` sub-patch or abstraction instance one more than the canvas of its box | ``record N: this canvas is nested D deep (sub-patches and abstraction instances), more than pdlang's limit of 2048 (MAX_CANVAS_DEPTH)`` (the `#N canvas` record); for an abstraction ``abstraction `NAME` (`FILE`): this canvas is nested ...`` (its box) |
| `pdparse::MAX_CANVASES` | 4095 | canvases of a patch, the root included: the k-th canvas's nodes are numbered from `SUB_BASE * k` (`SUB_BASE` = 2^20), and a node number must fit 32 bits | ``record N: this canvas is canvas K of the patch (sub-patches and abstraction instances), more than pdlang's limit of 4095 (MAX_CANVASES)`` |
| `resolve::MAX_SIGNAL_DEPTH` (`lower/resolve.rs`) | 2048 | the depth of the signal graph feeding a sink: a box whose output is resolved inside 2048 nested resolutions (each box's input is resolved inside its own) is refused: `osc~ -> 2047 x [*~ 1] -> dac~` compiles, one more `*~` is refused at the `osc~` | ``` `CLASS` (object N): the signal chain through it is more than 2048 objects deep, pdlang's limit (MAX_SIGNAL_DEPTH)``` (the first box past the limit, counted from the sink) |
| `MAX_DEPTH_SIM` (`pdlang-control` `control/sim.rs`) | 4096 | the nesting of synchronous control messages the compile-time simulation (the static loadbang / timed schedule) follows: a send nested inside 4096 others is refused. Its text says why: when an object on the nesting is entered again while its own send is in progress, a message loop; else a chain of distinct objects (`loadbang -> [1( -> 4480 x [+ 1]`) | a chain: ``` `CLASS` (object N): a control message chain more than 4096 messages deep is not supported```; a loop: ``` `CLASS` (object N): control message recursion (a message loop) is not supported``` (the box the 4097th nested message reaches) |

Stack per level, measured as the smallest main-thread stack (`ulimit -s`) a compile passes with, at two depths of each
probe (`osc~ -> N x [*~ 1] -> dac~`; N nested `[pd]` sub-patches or N nested abstractions passing an `osc~` out), the
same in the three modes: a release build 2.4 KB a signal-chain level (2.4 MB at 1000, 4.7 MB at 2000) and 2.0 KB a
canvas level (2.0 MB at 1000), so a patch at both limits fits an 8 MB main thread; a debug build 20 KB a signal-chain
level and 8.6 KB a canvas level, so a compile at the limits needs about 41 MB (signal) and 18 MB (canvases), more
than an 8-10 MB main thread holds. So the driver (`main_entry` in `crates/pdlang-driver/src/lib.rs`) runs every
command on a thread of 256 MB (`MAIN_STACK_BYTES`), and a debug build refuses a deep patch as a release build does.
The wasm32 compiler calls the driver on its main stack (`pdlang_run`). A build of the compiler with a smaller stack
(the wasm32 compiler's `WASMC_STACK_MB`) sizes it from these numbers; a unit test at the limits runs its body on a
thread of its own stack (`lower/resolve/depth_tests.rs`, `pdtree/depth_tests.rs`: 256 MB).

### 2.24 Atom typing in the pd modes: `inf`, `nan` and `+5` are symbols (steps 1 to 3 built)

Status: steps 1 to 3 of the build steps below are built: Pd's float rule has one implementation, and every
message-box atom and every object box's creation argument is read through it in the pd modes; step 3 includes the
plan's node check of every control binop's argument, so a box no message reaches is refused as a fed one is (the
binop paragraph after the "After step 3" table), and the class check reads the typed creation arguments of every
lowered class whose Pd creator declares them (the paragraph after it). Steps 4 (GUI fields,
other records and the remaining ARG sites) and 5 (hvcc mode) are not built. The site table is generated at the build;
the probes' first results are measured on an earlier tree, their results after steps 2 and 3 are the compliance suite's
`atyp_` rows.

**Pd's rule.** Pd types every atom of a file once, as it reads the text (src/m_binbuf.c `binbuf_text`, :68 at
f009fd8d). The `floatstate` machine (:90-170) walks the atom's characters. An optional `-`, then digits with an
optional `.` and digits (or `.` and digits), then an optional `e` / `E`, an optional sign and digits. Only the accepting
states 2, 4, 5 and 8 make a float (:172-174, `SETFLOAT(ap, atof(buf))`). A `$N` is a dollar (:179-189). Everything else is a
symbol (:190). This one rule covers a message box's atoms, an object box's creation arguments and every other
record's atoms (`#X array`, `#A`). After the read, nothing types an atom again. A symbol stays a symbol wherever it
goes: `atom_getfloat` / `atom_getfloatarg` of a symbol is 0 (src/m_atom.c:13-17, :40-46). A class whose creation
method is typed (`A_FLOAT` / `A_DEFFLOAT`, e.g. `+`, x_arithmetic.c:759-760) refuses a symbol argument, so the box is
not created (`bad arguments for message '+' to object 'objectmaker'`, m_class.c:1160-1161). A symbol selector at a
float-only inlet posts `no method for 'inf'` (m_class.c:300) or `inlet: expected 'float' but got 'symbol'`
(m_obj.c:86), and the message is dropped.

Rust's `f64::from_str` accepts more than Pd. It takes `inf`, `infinity` and `nan` in any case with an optional sign,
and it takes a leading `+`. Every other text is read the same way by both: `1.`, `.5`, `-.5`, `1e5` and `1e39` are numbers (`1e39`
overflows to inf in both); `0x10`, `1e`, `-` and `.` are not. So the texts on which pdlang and Pd differ are exactly
`[+-]?(inf|infinity|nan)` (any case) and `+` followed by a Pd float.

**Where pdlang types atoms.** The lexer follows Pd: its `floatstate` steps (`pdlex.rs` `float_step`) make
`Kind::Float` only in the accepting states. `pdlex::pd_float_text(&str) -> Option<f64>` runs the same steps over an
atom's text, so Pd's rule has one implementation; `expr::pdfold::pd_float_atom` re-exports it for the `expr`
family's atoms (`expr/boxes.rs`, `control/ctlexpr.rs`) and the `dac~` / `adc~` channel arguments (`lower/signal.rs`,
where a symbol is channel 0, as in Pd). Next to it, `pdlex::atom_float(compat, t)` is the mode's reader:
`pd_float_text` in `Libpd` / `Pdlang`, `t.parse::<f64>().ok()` in `Hvcc` (Python's `float()` but `1_0`). The tree
drops the lexer's kinds. A message box keeps its atoms as text (`Node::body`, a `Vec<String>`), and each reader types
them again, now through `atom_float` (or `pd_float_text` where the reader runs in the pd modes only). An object
box's arguments are typed once, as the tree reads the file (`pdtree.rs:4015`): `atom_float` of the reading's mode,
so `[+~ inf]` holds `Arg::Sym("inf")` in the pd modes and `Arg::Num(inf)` in hvcc mode. The older parser
(`pdparse.rs:1398`) reads the file as hvcc does. Only hvcc mode's reading records an `inf` / `nan` text in
`Patch::nonfinite_args`, and `pdparse::check_nonfinite_args` (called from `lower/build.rs`) refuses one where hvcc
expects a float, with hvcc's text, in hvcc mode only.

**Every `parse::<f64>` / `parse::<f32>` site** outside `*tests.rs` is listed below, with the six `let x: f64 =
t.parse()` sites that read text the same way and every call of `atom_float` / `pd_float_text` outside the test
modules. *Reads* gives the kind of text the site reads:

- MSG: a message box's atom (a local or remote part, or a receiver name).
- ARG: a creation argument, or an object box's class text.
- GUI: a GUI record's field.
- REC: an atom of another record (an `#X array` size, `#A` values, a record selector).
- HVCC: text read by hvcc's Python rule, in hvcc mode only.
- OTHER: text that is no patch atom.
- TEST: an inline test module.
- COMMENT: a comment line.

*Pd's rule* is `yes` where the rule applies in the pd modes and the site differs from it. It is `held` where the
site agrees (it reads `atom_float` or `pd_float_text`, or a digit test or Pd's machine guards it), and `no` where the
rule does not apply. A classification script generated the table after step 3; it keeps the classification by
`path:line` and fails on a site it has no entry for. A site whose note says "`inf` guarded, `+5` not" refuses `inf`
with a digit test, but still reads `+5` as a number. Step 2 made every MSG `yes` site `held`, except two that read
in hvcc mode only and are HVCC `no` (`msg.rs:415`, hvcc mode's `biquad~` rule; `build_queue.rs:2194`, hvcc mode's
host symbols); the calls of `atom_float` / `pd_float_text` it added are listed after the parses. No MSG site is left `yes`; the
`yes` sites left are step 4's. Step 3 made the tree's creation arguments an `atom_float` call (`pdtree.rs:4015`,
`held`) and the older parser's an hvcc-only one (`pdparse.rs:1398`, HVCC); `ops.rs:367` reads Rust's rule on purpose:
a symbol argument whose text it reads as a number comes only from the pd reading, and the box is refused, as Pd
refuses it.

<!-- generated by sites.py on an earlier tree: 37 `parse::<f64>` / `parse::<f32>` sites outside `*tests.rs`, 6 inferred-type `f64` parses, 35 `atom_float` / `pd_float_text` calls -->

| Site | Reads | Pd's rule (pd modes) | What |
|---|---|---|---|
| `crates/pdlang-codegen/src/lower/queue_init.rs:3985` | OTHER | no | a C float literal of Pd's kernel |
| `crates/pdlang-codegen/src/lower/unit/loadfix.rs:71` | ARG | yes | `is_number_box`: a class text `[5]`; `inf` guarded, `+5` not |
| `crates/pdlang-control/src/control/build_queue.rs:2194` | HVCC | no | `bq_hv_host_syms`: hvcc mode's host symbols |
| `crates/pdlang-control/src/control/desugar.rs:49` | GUI | yes | `gui_name`: a GUI's send / receive name field |
| `crates/pdlang-control/src/control/desugar.rs:442` | OTHER | no | pdlang's default record of a bare GUI / control box |
| `crates/pdlang-control/src/control/desugar.rs:3614` | ARG | yes | a value box's name argument |
| `crates/pdlang-control/src/control/ext.rs:448` | OTHER | no | an external descriptor's `<inlet>=...:<default>` |
| `crates/pdlang-control/src/control/msg.rs:103` | COMMENT | no | doc comment of `c_float_literal` |
| `crates/pdlang-control/src/control/msg.rs:107` | OTHER | no | `c_float_literal`: Rust's own `{:?}` text of an f64 |
| `crates/pdlang-control/src/control/msg.rs:415` | HVCC | no | `hv_biquad_drops_ctl_msg`: hvcc mode's biquad~ message |
| `crates/pdlang-control/src/control/ops.rs:318` | HVCC | no | `py_float_accepts`: Python's `float()` |
| `crates/pdlang-control/src/control/ops.rs:367` | ARG | held | `binop_arg`: a symbol `inf` / `+5` argument (pd reading): refused, as Pd |
| `crates/pdlang-control/src/control/ops.rs:850` | OTHER | no | a C float literal (HvControlUnop.c) |
| `crates/pdlang-control/src/control/ops.rs:853` | OTHER | no | a C float literal (HvControlUnop.c) |
| `crates/pdlang-control/src/control/params.rs:108` | HVCC | no | an `@hv_param` field: Python's `float()` |
| `crates/pdlang-control/src/control/prims.rs:823` | HVCC | no | `py_float_ambiguous`: Python's `1_0` |
| `crates/pdlang-control/src/control/queue_libs.rs:190` | HVCC | no | an hvcc library abstraction's argument |
| `crates/pdlang-control/src/control/soundfiler.rs:874` | REC | yes | an `#X array` size |
| `crates/pdlang-control/src/control/soundfiler.rs:890` | REC | yes | an array's `#A` values |
| `crates/pdlang-control/src/control/text.rs:723` | REC | yes | a `text define -k` record's atoms |
| `crates/pdlang-driver/src/driver/diag.rs:1075` | ARG | yes | a diagnostic note's non-number argument |
| `crates/pdlang-driver/src/driver/help.rs:95` | ARG | yes | a bus class's name argument (help text) |
| `crates/pdlang-driver/src/driver/soundfile.rs:331` | TEST | no | inline test module |
| `crates/pdlang-front/src/expr.rs:697` | OTHER | no | an expr C literal (digit-led by the expr lexer) |
| `crates/pdlang-front/src/pdlex.rs:177` | MSG | held | `pd_float_text`'s value, after Pd's state machine |
| `crates/pdlang-front/src/pdlex.rs:190` | HVCC | no | `atom_float` in hvcc mode: Rust's parse |
| `crates/pdlang-front/src/pdlex.rs:361` | ARG | held | the lexer's `Kind::Float`, after Pd's state machine |
| `crates/pdlang-front/src/pdlex.rs:1069` | TEST | no | inline test module |
| `crates/pdlang-front/src/pdlex.rs:1350` | TEST | no | inline test module |
| `crates/pdlang-front/src/pdparse.rs:395` | ARG | no | `is_nonfinite_text`: hvcc mode's refusal set |
| `crates/pdlang-front/src/pdtree.rs:259` | ARG | yes | `is_text_define_args`: a first argument |
| `crates/pdlang-front/src/pdtree.rs:709` | REC | yes | `array_decls`: `#X array` / `#A` (hvcc: `float()`) |
| `crates/pdlang-front/src/pdtree.rs:1179` | ARG | yes | `array` / `text` box: a number first argument |
| `crates/pdlang-front/src/pdtree.rs:2267` | ARG | yes | `text sequence` arguments |
| `crates/pdlang-front/src/pdtree.rs:2740` | ARG | yes | a class text that is a number (`[$0]`) |
| `crates/pdlang-front/src/pdtree.rs:5695` | TEST | no | inline test module |
| `crates/pdlang-front/src/pdtree/boxindex.rs:123` | REC | yes | a record selector `#X 5;`: `inf` guarded, `+5` not |
| `crates/pdlang-codegen/src/lower/eval/tabsig.rs:158` (inferred) | REC | yes | `pd_atom_f32`: an array's size and `#A` values |
| `crates/pdlang-codegen/src/lower/unit/garrfold.rs:21` (inferred) | REC | yes | `atom_f32`: an array's size and `#A` values |
| `crates/pdlang-control/src/control/ops.rs:928` (inferred) | HVCC | no | `float_obj_value`: pd2hv's bare-number box |
| `crates/pdlang-control/src/control/prims.rs:235` (inferred) | HVCC | no | `array_size`: hvcc's `int(Decimal(t))` |
| `crates/pdlang-control/src/control/prims.rs:298` (inferred) | HVCC | no | an `#A` value hvcc writes as `float(v)` |
| `crates/pdlang-control/src/control/prims.rs:1367` (inferred) | REC | yes | `pd_text_f32`: an array's size, `#A` values, `const v` |
| `crates/pdlang-codegen/src/lower/switch.rs:109` | MSG | held | `one_number_msg`: a box of one float |
| `crates/pdlang-codegen/src/lower/unit/ext.rs:70` | MSG | held | `non_float_message`: an external's float inlet |
| `crates/pdlang-codegen/src/lower/unit/region.rs:743` | MSG | held | `sends_non_float`: one number or `$1` |
| `crates/pdlang-control/src/control/build_queue.rs:2916` | MSG | held | `pd_dsp_sender`: the value of `; pd dsp 1` |
| `crates/pdlang-control/src/control/build_queue.rs:4079` | MSG | held | `delread_msg_ok`: a delread~ message's atoms |
| `crates/pdlang-control/src/control/desugar.rs:936` | MSG | held | a source message's first atom: a float send |
| `crates/pdlang-control/src/control/desugar.rs:1115` | MSG | held | a method message's argument types |
| `crates/pdlang-control/src/control/desugar.rs:1142` | MSG | held | `set a b c d`: four numbers |
| `crates/pdlang-control/src/control/desugar.rs:1731` | MSG | held | `msg_sends_multi_list`: a list's first atom |
| `crates/pdlang-control/src/control/desugar.rs:1779` | MSG | held | a box of one float |
| `crates/pdlang-control/src/control/desugar.rs:1780` | MSG | held | a box `float N` |
| `crates/pdlang-control/src/control/desugar.rs:2235` | MSG | held | `numeric_list_msg`: every atom a number or `$N` |
| `crates/pdlang-control/src/control/desugar.rs:2888` | MSG | held | a clip~ feeder of one float |
| `crates/pdlang-control/src/control/desugar.rs:2983` | MSG | held | `symbol_led_msg_in`: a symbol first atom |
| `crates/pdlang-control/src/control/desugar.rs:4064` | MSG | held | a `; NAME ...` receiver name |
| `crates/pdlang-control/src/control/desugar.rs:4103` | MSG | held | a `send NAME` name |
| `crates/pdlang-control/src/control/desugar/iemmeth.rs:293` | MSG | held | an atom sent to an IEM GUI |
| `crates/pdlang-control/src/control/desugar/iemmeth.rs:414` | MSG | held | `number_like`: a number or `$N` |
| `crates/pdlang-control/src/control/desugar/iemmeth.rs:422` | MSG | held | `plain_name`: a GUI method's name argument |
| `crates/pdlang-control/src/control/desugar/iemmeth.rs:621` | MSG | held | an `init` method's flag |
| `crates/pdlang-control/src/control/desugar/iemmeth.rs:763` | MSG | held | an nbx method's literal arguments |
| `crates/pdlang-control/src/control/desugar/iemmeth.rs:1062` | MSG | held | `motion dx dy up`: the `up` atom |
| `crates/pdlang-control/src/control/makefilename.rs:846` | MSG | held | `set x` into makefilename |
| `crates/pdlang-control/src/control/msg.rs:283` | MSG | held | `parse_msg_tokens_pd`: every message atom (static, sim, queue) |
| `crates/pdlang-control/src/control/msg.rs:631` | MSG | held | a remote part's receiver name |
| `crates/pdlang-control/src/control/prims.rs:2023` | MSG | held | `symbol x`: a table name |
| `crates/pdlang-control/src/control/prims.rs:2043` | MSG | held | `symbol <number>` into an array's name inlet |
| `crates/pdlang-control/src/control/prims.rs:2344` | MSG | held | `set x` into a table reader: a number |
| `crates/pdlang-control/src/control/prims.rs:2354` | MSG | held | `set x` into a table reader: a name |
| `crates/pdlang-control/src/control/soundfiler.rs:665` | MSG | held | a soundfiler message's atoms |
| `crates/pdlang-control/src/control/symvals.rs:1315` | MSG | held | a `; NAME` receiver name |
| `crates/pdlang-front/src/pdlex.rs:188` | MSG | held | `atom_float` in the pd modes |
| `crates/pdlang-front/src/pdparse.rs:940` | MSG | held | `msg_box_let_kind`: a message box's float |
| `crates/pdlang-front/src/pdparse.rs:1398` | HVCC | no | `parse_patch` (hvcc's reading): `#X obj` args, `atom_float(Hvcc)` |
| `crates/pdlang-front/src/pdtree.rs:4015` | ARG | held | the tree's `#X obj` args: `atom_float` of the reading's mode |

Counts (kind, Pd's rule, sites): MSG held 34, ARG yes 8, ARG held 3, ARG no 1, GUI yes 1, REC yes 8, HVCC no 11, OTHER no 7, TEST no 4, COMMENT no 1.

**What hvcc mode keeps.** hvcc reads a message atom with Python's `float()`, which takes `inf`, `nan`, `+5` and
`1_0`. Its `ControlMessage.get_C_impl` writes `msg_setFloat(m, i, {float(e)}f)`
(hvcc/generators/ir2c/ControlMessage.py:57-60). The pd2hv message parser (interpreters/pd2hv/PdMessageObject.py)
keeps the atoms as strings. For a message atom `inf` that C line is `msg_setFloat(m, 0, inff);`, and `nan` gives
`nanf`. Neither is a C identifier, so hvcc's own build fails to compile. Probes a, b, e, h, i and j are
`ORACLE_ERR: compile failed`, with `inff` / `nanf` / `-inff` at `Heavy_heavy.cpp:138` / `:139` / `:143`. `+5`
compiles as `msg_setFloat(m, 0, 5.0f);`, and pdlang's hvcc build matches it: probe k passes `ci/probe.sh` (SNR inf,
native and wasm32). Creation arguments: pd2hv reads them with `float()` too (`PdParser.py:541-546`, `__is_float`
:832-839), and hvcc fails at generation; pdlang refuses those already (`check_nonfinite_args`, the
`tests/cases/hvrefused.mk` rows `e06`-`e11`). So hvcc mode keeps Rust's reading at every site: it matches Python's
`float()` except `1_0`, which `ops.rs:318` `py_float_accepts` and `prims.rs:823` `py_float_ambiguous` handle. pdlang's
hvcc mode compiles the `inf` / `nan` message probes today (rc 0), where hvcc cannot build them at all. Refusing them
would be a measured hvcc-parity change, kept as step 5, outside the pd-mode work.

**Probes** (plibpd, both pd modes, release build of that earlier tree; each probe drives a constant tone out of `dac~` from
its `loadbang`, frame 0 is shown). The libpd and pdlang modes give the same results on every row. The hvcc column is
hvcc's own build through `ci/probe.sh`, and pdlang's `-fcompat=hvcc` `render-emit-ctx` exit code:

| Probe | Shape | libpd | pdlang today (libpd / pdlang mode) | hvcc / pdlang hvcc mode |
|---|---|---|---|---|
| `pinf_a_msg` | `[inf 2(` -> `[+~ 3]` (a message atom, the selector) | 0.3, `+~: no method for 'inf'` | inf, no post | `inff`: compile fails / rc 0 |
| `pinf_b_list` | `[2 inf(` -> `[+~ 3]` (a list atom to the scalar right inlet) | 0.5, `inlet: expected 'float' but got 'symbol'` | inf | `inff`: compile fails / rc 0 |
| `pinf_c_sigarg` | `[sig~ 1]` -> `[+~ inf]` (a signal creation argument) | 0.1 (`atom_getfloatarg`: 0) | refused: hvcc's `creation argument 1 is the text inf` | not run / rc 15, the same refusal |
| `pinf_d_ctlarg` | `[2(` -> `[+ inf]` -> `sig~` -> `+~ 1` (a control creation argument) | 0.1, `+` not created (`bad arguments for message '+'`) | refused: hvcc's text | not run / rc 15, the same refusal |
| `pinf_e_dollar` | `[symbol inf(` -> `[$1 2(` -> `[+~ 3]` (`$1` fed by a symbol `inf`) | 0.3, `+~: no method for 'inf'` | inf | `inff`: compile fails / rc 15 (static schedule: `symbol`) |
| `pinf_f_unpack` | `[list inf 2(` -> `[unpack f f]` left -> `sig~` -> `+~ 1` | 0.1, `unpack: type mismatch` | inf | not run / rc 15 (static schedule: `unpack`) |
| `pinf_g_pack` | `[2 inf(` -> `[pack 0 0]` -> `[unpack f f]` right -> `sig~` -> `+~ 1` | 0.1, `inlet: expected 'float' but got 'symbol'` | inf | not run / rc 0 |
| `pinf_h_float` | `[inf(` -> `[f]` -> `sig~` -> `+~ 1` | 0.1, `float: no method for 'inf'` | inf | `inff`: compile fails / rc 0 |
| `pinf_i_nan` | `[nan(` -> `[+~ 3]` | 0.3, `+~: no method for 'nan'` | nan | `nanf`: compile fails / rc 0 |
| `pinf_j_minf` | `[-infinity(` -> `[+~ 3]` | 0.3, `+~: no method for '-infinity'` | -inf | `-inff`: compile fails / rc 0 |
| `pinf_k_plus` | `[+5(` -> `[+~ 3]` (a leading `+`) | 0.3, `+~: no method for '+5'` | 0.8 | 5.0, pdlang matches (SNR inf) / rc 0 |
| `pinf_l_route` | `[inf(` -> `[route float]`, each outlet to a `print` | `rej: inf` (the reject outlet) | `flt: inf` | not run / rc 0 |

**After step 2** the twelve probes are the compliance suite's `atyp_` rows (`tests/cases/atomtype.mk`,
`tests/patches/atomtype/`, the same patches renamed `atyp_<letter>_...`), each in libpd and pdlang mode against
libpd; both modes give the same result on every row. No probe renders inf, nan or 5 any more:

| Row | pdlang (libpd / pdlang mode) | Check |
|---|---|---|
| `atyp_a_msg`, `atyp_i_nan` | Pd's audio (0.3): the symbol message is dropped at `+~`, without Pd's `no method for` post | `exact`, `trace-except 'no method for'` |
| `atyp_l_route` | `rej: inf`, as Pd | `exact`, `trace` |
| `atyp_b_list`, `atyp_j_minf`, `atyp_k_plus` | refused: ``symbol atom `inf` `` / `` `-infinity` `` / `` `+5` ``: symbols other than `stop` are not supported by the static schedule | `refused` |
| `atyp_e_dollar`, `atyp_f_unpack`, `atyp_g_pack`, `atyp_h_float` | refused: the symbol reaches an `unpack` (a hidden one for e), `pack` or `f`: value computation is not modelled by the static loadbang schedule | `refused` |
| `atyp_c_sigarg`, `atyp_d_ctlarg` | refused as before, with hvcc's `creation argument 1 is the text inf` (until step 3, below) | `refused` |

Since the static schedule posts Pd's error for a symbol or a selector a signal object's inlet has no method for
(docs/DESIGN-control-runtime.md section 106), `atyp_a_msg`, `atyp_i_nan`, `atyp_j_minf` and `atyp_k_plus` build with
Pd's `+~: no method for '<sel>'` post and `atyp_g_pack` (a pd-mode `pack` is Pd's) with `inlet: expected 'float' but
got 'symbol'`, each `exact` and `trace`; `atyp_f_unpack` stays refused. `atyp_b_list` builds too, with that post, the
list spread over `+~`'s inlets, and `atyp_e_dollar` with `+~: no method for 'inf'` (docs/DESIGN-control-runtime.md
section 27 item 9).

**After step 3** the creation-argument probes are `atyp_` rows too, in libpd and pdlang mode against libpd, each
giving the same result in both modes:

| Row | Shape | pdlang (libpd / pdlang mode) | Check |
|---|---|---|---|
| `atyp_c_sigarg` | `[sig~ 1]` -> `[+~ inf]` | Pd's audio: `+~` (`A_GIMME`) reads the symbol argument as 0 | `exact`, `trace` |
| `atyp_m_selarg` | `[symbol inf(`, `[inf(` -> `[sel inf]`; `[nan(` -> `[route nan]` | `SELHIT: bang`, Pd's `select: no method for 'inf'` post, `RHIT: bang`, as Pd | `exact`, `trace` |
| `atyp_n_symarg` | `[symbol inf]`; `[1(` -> `[list append +5]` | `SYM: symbol inf`, `LST: 1 +5`, as Pd | `exact`, `trace` |
| `atyp_d_ctlarg`, `atyp_o_fooctl` | `[2(` -> `[+ inf]` / `[+ foo]` -> `sig~` | refused: `` `+` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments) ``; no golden, Pd does not create the box | `refused` |
| `atyp_p_binfoo` | `[+ foo]` no message reaches, beside `osc~` -> `dac~` | refused, the same text; Pd posts `couldn't create` and runs the patch without the box | `refused`; `-hvcc`: `exact`, `trace` (k = 0, the `binop-argument` warning) |
| `atyp_q_divfoo`, `atyp_r_mmlfoo` | `[7(` -> `[div foo]` / `[min foo]`, `[max foo]`, `[log foo]` | refused, the same text for each box | `refused`; `-hvcc`: `refused`, the node check's text |

A control binop's creation method is one `A_DEFFLOAT` (src/x_arithmetic.c:759-903; `log` too), so Pd refuses a
symbol first argument and ignores the arguments after it; `atan2` declares none and ignores any (:930-931). In the pd
modes pdlang refuses such a box with the text above wherever the binop's argument is read: the static schedule's and
the queue's simulation, and the plan's node check (`ControlPlan::bmc_node_checks`), which reads every control binop
of the patch, fed or not; each calls `ops::binop_arg_mode`. So a box no message reaches is refused too (Pd does not
create it and runs the patch without it; pdlang refuses rather than drop it), and `[div foo]` / `[min foo]` /
`[max foo]` / `[log foo]` get Pd's text. A signal binop (`+~`, `A_GIMME`) keeps reading a symbol as 0 with the
warning, as Pd reads it. hvcc mode is unchanged: the node check reads hvcc's way (`ops::binop_arg`), BF-5's 0 and its
warning for `foo` (an unfed `[+ foo]` builds), `a control binop needs no creation arg or one number` for a fed `div` /
`min` / `max` symbol argument, `+5` read as 5, and `inf` / `nan` refused by `check_nonfinite_args`.

The same rule holds for every class pdlang lowers or drops whose Pd creator is typed, at the class check. The pd
modes' class check (`control/classes.rs` `check_node_class`, run on every node, connected or not, after every
other check accepted the patch) reads each box of `PD_TYPED_CREATORS`, a table of those classes' declared types from
their `class_new` / `class_addcreator` calls (the binops and `clip`, `f` / `float`, `i` / `int`, `spigot`, `moses`,
`swap`, `change`, `delay`, `metro`, `line`, `timer`, `random`, `openpanel`, `table`, the MIDI objects, `makenote`,
`poly`, `env~`, `threshold~`, `delwrite~` / `delread~` / `delread4~` / `vd~`, the filters, `s~` / `send~` / `catch~`,
`clip~`, `phasor~`, `cos~`, `osc~`, `vcf~`, `block~` / `switch~`). It reads them as `pd_typedmess` does: a symbol in a
float slot fails the box, with the text above, and the arguments past the declared ones are not read. So does a
nonzero number in a table or delay-line name's `A_DEFSYM` slot (`table`, `delwrite~`, `delread~`, `delread4~` /
`vd~`; src/m_class.c:1127-1146), while a 0 there is the empty symbol; the other symbol slots (a `delay` / `metro` /
`timer` time unit, a signal bus name) are read by the checks of those objects. The delay lowering builds its lines
before the class check runs, so it gives the same reason for a nonzero delay-line name itself
(`lower/delay.rs` `pd_numeric_name`), builds a `delwrite~ 0` as Pd's line named `delwrite~` (src/d_delay.c:93) and
refuses a reader named 0, which reads no line in Pd (zeros, no post), as it refuses any reader no `delwrite~`
writes (`tests/cases/delname.mk`). A `$`-led argument is the
abstraction's to fill, and an `@`-led one is a marker of pdlang's own rewrites (`desugar::PD_CLIP_CELL`), so neither
is read. A box an earlier check refuses keeps that check's text (`lop~ foo` with its cutoff inlet unconnected:
`cutoff arg is not a number`; `[osc~ foo]`, `[delay foo]`), so only a patch every earlier check accepted gets the new
refusal. The unconnected-box pass (`classes::dropped_box`) does not drop such a box: it is refused, as an unconnected
`[+ foo]` is. A never-fires or display chain holding one (`[loadbang] -> [openpanel foo] -> [print]`) is dropped, as
before, but its warning is that box's reason, at that box (`desugar/neverfire.rs`): Pd does not create the box, so the
chain sends nothing in Pd either. hvcc mode reads the arguments its own way and is unchanged (pdlang builds
`[phasor~ foo]` there, which hvcc's pd2hv rejects). The rows are the compliance suite's `pcra_` family
(`tests/cases/pcrarg.mk`): a refused row per class a census probe reaches, the never-fires drop as a `warned` row
(the libpd oracle renders no golden of a patch with a box Pd could not create), an abstraction's `[phasor~ \$1]`
built against libpd, and `-hvcc` `compiles` / `exact` rows for `[phasor~ foo]` and an unconnected `[+ foo]`. The
symbol slots (`A_SYMBOL` / `A_DEFSYM`, where Pd fails a non-zero float) are not checked.

A symbol selector the static schedule drops at a signal inlet starts with a letter (`inf`, `nan`; also `foo`); one
starting with a sign (`-infinity`, `+5`, and likewise `-foo` or `+x` at the base) is refused. Dropping those too, and
Pd's post for each drop, is the separate work of point 4 below.

No `.pd` in the tree has a message-box atom `inf` / `nan` / `infinity` or `+N`. `git grep` over `*.pd` finds `inf` /
`nan` only as creation arguments in the hvcc-mode `hvrefused` rows, `hvfctl-f76_at14` (`atan2 inf`, an argument hvcc
never reads) and `print` names. So the message-atom step moves no existing suite row; only the new probe rows move.

**The design.**

1. *One shared predicate, one machine.* Move `pd_float_atom` from `expr/pdfold.rs` to the lexer as
   `pdlex::pd_float_text(&str) -> Option<f64>`, built on the same `floatstate` steps the lexer runs
   (`pdlex.rs:271-324`), factored into one step function. Then Pd's rule has one implementation, and `pdfold::pd_float_atom` becomes a re-export. Next to it
   goes the mode's reader, `pdlex::atom_float(compat: CompatMode, t: &str) -> Option<f64>`: `pd_float_text` in
   `Libpd` / `Pdlang`, `t.parse::<f64>().ok()` in `Hvcc` (today's reading, Python's `float()` but `1_0`). Every `yes`
   site in the table calls `atom_float` and every HVCC / OTHER site stays as it is. A `held` site calls
   `pd_float_text` directly.
2. *Message atoms stay text.* The alternative was to carry the lexer's typed atom through the tree: `Node::body` as
   a `Vec<Atom { text, kind }>`, built in `pdtree` from `pdlex::Token::kind`. It would type an atom once, as Pd
   does. But `Node::body` is read as strings throughout the control crate, and the predicates in the table would
   still need the mode, because hvcc mode reads `+5` as a number. Not chosen: `atom_float` gives the same result at
   the 33 MSG sites without changing the `Node` type. The patch's `compat` reaches every site that holds the
   `Patch`. The sites that take only a `Node` get a `CompatMode` parameter, as `msg::split_msg_in(compat, n)`
   already has. `parse_msg_tokens_pd` (`msg.rs`) is the one that matters: it is the static schedule's, the
   simulation's and the queue's message parse (callers in `plan.rs`, `sim.rs` and `qsim.rs`, each passing the
   patch's `compat`).
3. *Creation arguments are typed at the tree, per mode.* `pdtree.rs:4007` (and `pdparse.rs:1392`) build
   `Arg::Num` / `Arg::Sym` with `atom_float(compat, t)`, so `[+~ inf]` holds `Arg::Sym("inf")` in the pd modes.
   `nonfinite_args` and `check_nonfinite_args` become hvcc-mode only (the tree records them only when `compat` is
   `Hvcc`). A pd-mode class then reads a symbol argument as Pd does. An `A_GIMME` class reading
   `atom_getfloatarg` gets 0 (`+~`, `sig~`, and the `dac~` channel precedent above). A class with a typed creation
   method is not created; pdlang refuses it in the pd modes with a Pd-worded text naming Pd's
   `bad arguments for message 'CLASS' to object 'objectmaker'`, never hvcc's.
4. *What the pd modes then do with a symbol where Pd drops it.* A symbol message is refused on the static schedule
   in the pd modes (AGENTS.md section 6). So after step 2, probes a, b, e-k stop rendering inf and are refused, or
   built where the static schedule already drops the symbol as Pd does (a and i render Pd's 0.3; "After step 2"
   above). That move from a wrong value to a refusal is the step's purpose. Rendering Pd's 0.3 on the refused rows
   needs the static schedule and the queue to drop a symbol at a float-only inlet, and Pd's post for each drop. That
   is separate work, measured on these probes.

**Build steps, in order** (each with the rows and tests that pin it):

| Step | Change | Pins (tests / rows to update or add) | irdiff |
|---|---|---|---|
| 1 (built) | `pdlex::pd_float_text` + `atom_float`; `pdfold::pd_float_atom` re-exported; no caller changes | `expr/pdfold_tests.rs:25` `pd_float_atoms_follow_binbuf_text` moves to `pdlex` and gains `inf`, `-Infinity`, `NaN`, `+.5`, `1.e5`, `-0`; `atom_float` both-mode cases; the expr / `dac~` users unchanged (`ctlexpr` and `expr` suite rows) | hvcc and libpd `differing=0` (no output may move) |
| 2 (built) | the MSG sites call `atom_float(compat, t)` (or `pd_float_text` where they read in the pd modes only), starting with `parse_msg_tokens_pd`, whose callers pass the patch's mode | the twelve probes above as the `atyp_` suite rows; unit tests `control/atomtyp_tests.rs` (`parse_msg_tokens_pd`, `numeric_list_msg`) and `pdparse.rs` `msg_box_let_kind_types_atoms_per_mode`, for `inf`, `+5` in the pd modes and hvcc mode; no existing row moves (grep above) | libpd and pdlang `--all --base-tree --allow-lift`: `differing-outside-new=0`; hvcc `differing=0` |
| 3 (built) | creation arguments per mode (`pdtree.rs:4015`; `pdparse.rs:1398` keeps hvcc's reading); `check_nonfinite_args` hvcc-only; a Pd-worded refusal for typed-creation classes; `atom_getfloatarg` 0 for `A_GIMME` classes, class by class | `control/tests.rs:577-600`, `binfull_tests.rs:286-302`, `tabsend_tests.rs:115`, `tabreceive_tests.rs:115-121` (each asserts `check_nonfinite_args` in a given mode: their pd-mode cases change); `tests/cases/hvrefused.mk` `e06`-`e11` unchanged (hvcc rows); probes c / d as suite rows; the plan's binop node check per mode (`pdlog_tests.rs` `creation_arg_by_mode`, `atomtyp_tests.rs`, rows `atyp_p`-`atyp_r`, `fbat-f74_dv12`); `desugar.rs:3931`, `desugar/dial.rs:124`, `desugar/trace.rs:80` (read `nonfinite_args`) | as step 2 (pd modes: the newly lifted rows are `tag=lifted`); hvcc `differing=0` |
| 4 | the GUI / REC / remaining ARG sites: `desugar.rs:49` `gui_name`, `text.rs:723`, `soundfiler.rs:874` / `:890`, `tabsig.rs:158`, `garrfold.rs:21`, `prims.rs:1367`, `pdtree.rs:259` / `:709` / `:1179` / `:2267` / `:2740`, `boxindex.rs:123`, `loadfix.rs:71`, `desugar.rs:3614`, the driver's `diag.rs:1075` / `help.rs:95` notes | a probe per record kind (`#A 0 inf`, `#X array a inf`, a GUI send name `inf`, `[text define]` holding `inf`, `[+5]` as a class), both pd modes vs libpd | as step 2 |
| 5 (optional, hvcc) | hvcc mode refuses a message atom `inf` / `nan` / `infinity`, as hvcc's C does not compile (`inff`) | probes a, b, h-j as `-hvcc` `refused` rows in `hvrefused.mk` | hvcc `--base-tree`: only the new rows differ |

The steps after 1 are independent of each other. Step 2 fixes the case of `[inf 2(` -> `+~`, which no longer renders
inf: it renders Pd's audio (row `atyp_a_msg`).

## 3. The `expr` grammar

### 3.1 What the oracle actually accepts

* **`expr~`** is parsed by hvcc's Arpeggio PEG [H22]: precedence (low→high) `||`, `&&`, `|`, `^`, `&`, `== !=`,
  `<= >=`, **`< >` (a SEPARATE, tighter level than `<= >=`)**, `<< >>`, `+ -`, `* / %`, unary `- ~ !`, primary; variables
  `$[fisv]N`; 47 function names (`abs` … `trunc`, incl. `nearbyint`; `size` / `sum` commented out); args separated by
  `\,`; numbers `\d+\.\d+` | `\d+` (no exponent, no leading dot, no hex). The AST folds every binary level LEFT-to-right and
  unary right-recursively [H23].
* **control `expr` is not parsed by hvcc at all**: the text is rewritten into a C expression (`\,` → `,`, `$fN` / `$iN` →
  `((float|int)(args[N-1]))`, function names → `hv_*`) and compiled by the C compiler [H24]. Its accepted language is C's
  expression grammar over those names: whatever compiles (incl. `?:`, exponent and hex literals, C's `<`/`<=` at ONE level).
  `$s` is unsupported (`todo(dgb)`). Multiple `\;` expressions are split into separate objects (reversed for `expr`) [H12].
* hvcc has **no `fexpr~`** (no file under `hvcc/` or `tests/` mentions it), no tables (`name[i]`), no `$x`/`$y` history,
  no strings, no `=` store.
* **Pd's `x_vexp`** [P3]–[P5]: an operator-precedence parser; levels (low→high) `;`, `,`, `=`, `||`, `&&`, `|`, `^`, `&`,
  `== !=`, `< <= > >=` (ONE level), `<< >>`, `+ -`, `* / %`, unary `- ~ !`, then `] [ ) (`; it splits at the LAST
  lowest-precedence operator (`<= pre`), i.e. binary operators are left-associative; tables `name[expr]`, `$sN[...]`,
  `fexpr~`'s `$xN[k]` / `$yN[k]`, quoted strings, `=` stores.
* Corpus (measured, `expr_inventory.txt`): 76 `expr`, 79 `expr~`, 0 `fexpr~`; operators used: all of `|| && | ^ & == != <
  > <= >= << >> % ~ !`; variables `$f $i $v`; 1 multi-expression box each; none of `?:`, `=`, `$s`, tables, history,
  strings, exponent / hex literals.

### 3.2 The grammar pdlang accepts (EBNF; one grammar, two precedence profiles)

```ebnf
box         = expression , { "\;" , expression } ;             (* one outlet per expression *)
expression  = binary(0) ;
binary(p)   = unary , { BINOP(q) , binary(q+1) }  (* while level(BINOP) = q >= p ; left-assoc *) ;
unary       = ( "-" | "~" | "!" ) , unary | postfix ;
postfix     = primary , [ "[" , expression , "]" ] ;            (* tables / history: Pd profile only *)
primary     = number | variable | call | "(" , expression , ")" | symbol ;
call        = FUNC , "(" , [ expression , { "," , expression } ] , ")" ;   (* "," is the file's "\," *)
variable    = "$" , ( "f" | "i" | "s" | "v" | "x" | "y" ) , DIGIT , { DIGIT } ;
number      = DIGIT+ , [ "." , DIGIT* ] , [ EXP ] | "." , DIGIT+ , [ EXP ] ;  EXP = ( "e" | "E" ) , [ "+" | "-" ] , DIGIT+ ;
```

| level | `hvcc-expr~` profile [H22] | `pd` / control-`expr` (C) profile [P3] |
|---|---|---|
| 1 | `\|\|` | `\|\|` |
| 2 | `&&` | `&&` |
| 3 | `\|` | `\|` |
| 4 | `^` | `^` |
| 5 | `&` | `&` |
| 6 | `== !=` | `== !=` |
| 7 | `<= >=` | `< <= > >=` |
| 8 | `< >` | `<< >>` |
| 9 | `<< >>` | `+ -` |
| 10 | `+ -` | `* / %` |
| 11 | `* / %` | |

The `expr~` profile reproduces hvcc's (non-C) split of the comparison level, because hvcc is the parity oracle; the
difference is observable (`a < b <= c`) but 0 corpus boxes mix the two. Numbers in the `hvcc-expr~` profile reject
exponents / leading dots with a diagnostic naming hvcc's restriction; the control-`expr` profile accepts C's. Feature gates
(`$s`, tables, history, `=`) are parse-level diagnostics ("hvcc does not support …") rather than grammar holes, so the error
names the construct and its position. The expr lexer runs over the box's atoms joined by single spaces (the atom
boundaries do not delimit expr tokens: `$f1*2` is one Pd atom), positions mapped back to file:line:col through the atom
table.

### 3.3 Technique: hand-written precedence climbing (Pratt), not an LALR(1) generator

* **Error messages.** Precedence climbing knows, at every failure, the operator it is parsing and the token it expected
  ("expected `)` to close the call to `atan2` opened at 4:18"); errors carry the atom's file:line:col. An LALR(1)
  generator (lalrpop) reports "unexpected token, expected one of [...]" over its terminal set unless every error state is
  hand-annotated; good messages need extra grammar work there.
* **Maintainability.** The grammar is ~10 levels of one rule shape; the precedence profile is a TABLE (§3.2), so supporting
  both hvcc's and Pd's ladder is a data change, not a second grammar. A generator adds a build-time code-generation step and
  a new crate dependency (`Cargo.toml` is pinned). The RESEARCH note
  (Part C.2/C.4) names hand-written Pratt as the always-viable fallback; it also says `pest` is "already a pdlang
  dependency" — **measured false**: `Cargo.toml` depends on `inkwell` only. That removes the note's main reason to
  prefer `pest` (no new dependency), so the fallback becomes the choice; C.5 Q1 (does `pest`'s PrattParser reproduce hvcc's
  associativity?) is moot because the hand-written table encodes it directly.
* **Fidelity.** Pd's own `x_vexp` IS an operator-precedence parser [P4] [P5] (it picks the last lowest-precedence operator
  = left-associative binaries, unary right-recursive) — precedence climbing reproduces it level for level; hvcc's PEG folds
  left-to-right [H23], same associativity. LL(k) recursive descent without precedence climbing would need one function per
  level per profile; LALR(1) would need `%left` declarations per profile and two grammars or a generated pair.
* The `.pd` RECORD grammar needs no parser generator either: it is a flat record list whose structure is the canvas stack
  (`#N canvas` push, `#X restore` pop) — a loop over `pdlex::Record`s (RESEARCH Part C.4: "a small hand-written record
  lexer fits better than a full PEG").

### 3.4 Built (S8 step 1): the parser and control `expr` on the static schedule

* **Parser** (crates/pdlang-front/src/expr.rs): §3.2's grammar by precedence climbing, the two profiles as the `level()` table
  (`Profile::HvccSignal` for `expr~`, `Profile::Control` for control `expr` / Pd). The lexer runs over the box's raw atoms
  (pdtree keeps an `expr` box's atoms in `Node::body`, escapes included) joined by single spaces; every token keeps its
  (atom, byte offset), and a diagnostic carries it as an `[expr-at A:O]` marker that the driver turns into file:line:col
  (`driver/diag.rs`). Numbers: the expr~ profile takes hvcc's `D+` / `D+.D+` only; the control profile takes C's decimal,
  octal and hex ints (`int`, refused above `INT_MAX`: C widens them to a target-sized type) and C's floating literals
  (`double`), no suffixes. Feature gates (parse-level diagnostics naming the construct): `$s`, `$x` / `$y`, tables
  `name[...]` / `$x[...]`, `=`, strings, `$v` in a control `expr` (hvcc's `bind_expr` binds only `$f` / `$i`), C's `?:`
  and comma operator. The 47 function names with their arity; more than 100 variables (hvcc's `MAX_EXPR_ARGS`) refused.
  Unit tests (`expr::tests`): every adjacent level pair of both profiles, associativity, `a < b <= c` per profile, every
  function and its arity error, every error class with its position, and all 155 corpus boxes
  (`crates/pdlang-front/testdata/ctlexpr/expr_boxes.txt`: 76 `expr`, 79 `expr~`) parse.
* **Control `expr`, hvcc mode** (`crates/pdlang-front/src/expr/cfold.rs`, `crates/pdlang-control/src/control/ctlexpr.rs`): hvcc compiles the box as ONE C++
  expression returning `float` [H24], so the compile-time fold reproduces C's typing: `int` / `float` / `double` values,
  the usual arithmetic conversions, integer `/` and `%`, `int`-valued comparisons and logic, short-circuit `&&` / `||`,
  `if()` as `?:` (common type, one branch evaluated), `hv_*_f` as libm `float` calls on the host libm, `trunc` /
  `nearbyint` as `<cmath>` overloads, `drem` in double, `fact` / `imodf` as HvControlExpr.h. Refused with the construct
  named: C's undefined cases (int overflow, int `/` `%` by zero, float -> int out of range or NaN, a shift count outside
  0..31), an int-only operator on a float (hvcc's C build fails), `fmaxf` / `fminf` of a +0 / -0 pair, `copysign` from a
  NaN, and a NaN result a receiver could observe (only another `expr`, a comparison / `&&` / `||` binop or a `__var`
  passing on to one may receive it; hvcc's own native and emcc builds print `-nan` / `nan` differently on 4 of hvcc's 7
  NaN vectors). Inlets and outlets as pd2hv: the inlet count is the
  largest variable (at least 1), a `\;` box is split into one object per expression in REVERSED order (outlet j carries
  expression n-1-j; the split objects fire j = 0, 1, ...), `cExpr_onMessage`'s inlet rules. Only the static loadbang
  instant folds an `expr`: one reached from a `del` dispatch, on the timed schedule or in a patch only the run-time
  queue lowers is lowered on the run-time control queue (§3.6).
* **libpd / pdlang mode** (where Pd's rule is not built the pd modes keep hvcc's): the same
  fold, typing and refusals; only a multi-expression box's outlets follow Pd (`expr_bang`: every expression evaluated,
  then outlet k = expression k from the last outlet to the first). Pd's own `x_vexp` semantics (its number and integer
  rules, `$s`, tables, strings, its function set) are §3.7; `expr~` is §3.5 and §3.8,
  the run-time queue §3.6 and `fexpr~` §3.9.
* **Measured**: 40 of hvcc's 47 run vectors (48 methods, `test_complex_expr2` commented out upstream) line-exact
  native + wasm vs the golden and hvcc, ARM links; the 7 left out print a NaN (gated since, by the NaN rule).
  All 47 are the
  `ctlexpr-test-*-hvcc` rows of the compliance suite's `tests/cases/ctlexpr.mk` (the `tests` leg of `full`), each
  line-exact vs hvcc's own C (HV_SIMD_NONE, gcc; the hvcc goldens of `tests/README.md`), natively and as a wasm32
  render, and linked for thumbv7em.

### 3.5 Built (S8 step 2): `expr~` in hvcc mode

* **Lowering** (`crates/pdlang-codegen/src/lower/sigexpr.rs`): `expr~` is a signal node of the per-sample walk, `Signal::Expr(key, the
  outlet's expression, the box's inlet signals)`, evaluated by `eval_sig_expr` from the parsed tree (pdlang's own
  parser and IR emitter). hvcc's semantics: pd2hv splits a `\;` box into one `__expr~` per expression NOT reversed
  (outlet j = expression j), each with the box's inlet count; every `$vN` / `$fN` is input buffer N-1, a SIGNAL (an
  unconnected inlet is the zero buffer). Each operator / function is HvMath.h's `HV_SIMD_NONE` `__hv_<op>_f` in binary32:
  a literal converted to float, `-x` as `0.0f - x`, `/` guarded to 0, `%` as `fmodf` then `rintf` below zero / `floorf`
  above, comparisons `1.0f` / `0.0f` (ordered, `!=` unordered), `&&` `||` `!` `if` testing `!= 0`, the bit and shift
  operators on C's `(int)` (x86's INT_MIN for a NaN or out-of-range operand, the shift count mod 32), `int` / `trunc`
  as `__hv_cast_fi_expr` (`rintf` below zero, `floorf` above), `modf` as `fmodf(x, 1)`, `imodf` as `truncf`, `fact` as
  its float loop (a constant table), `ldexp` with C's `(int)` exponent. Libm functions are `nobuiltin` calls to the
  target's libm, exact ones LLVM intrinsics; no fast-math flag.
* **Refused, each named** (libpd / pdlang mode: §3.8): `$i` and `drem`
  (hvcc's expr~ build fails), a message connection into an inlet (hvcc's C generator fails: `SignalExpr` has no
  `get_C_onMessage`), a let the box does not have. `fexpr~` keeps its "unsupported object class" text in hvcc mode
  (the pd modes lower it, §3.9).
* **Measured**: 43 of the 50 methods of hvcc's `tests/test_signal_expr.py` (48 run) line-exact native + wasm vs the
  golden and hvcc, ARM links, plus 4 probes and one negative; with `test_isnan` (its `expr log(-1)` is
  fired from a `del`, §3.6): 44 of 50. All 48 run methods (and `test-add`, which no method runs) and the 4 `p137`
  probes are the `-hvcc` rows of the compliance suite's `tests/cases/sigexpr.mk` (the `tests` leg of `full`), each
  rendered from the tapped copy (a `dac~` on every `expr~` outlet), its audio exact and its trace line-exact vs hvcc's
  own C (HV_SIMD_NONE, gcc; the hvcc goldens of `tests/README.md`), natively and as a wasm32 render, and linked for
  thumbv7em; `p137_outlets-hvcc` also holds that the outlets print in hvcc's order, not control `expr`'s reversed one.

### 3.6 Built (S8 step 3): control `expr` on the run-time control queue

* **Lowering**: a control `expr` reached from a `del` / `metro` dispatch, or in a patch the run-time queue lowers, is a
  queue expression `QE::Expr(expression, values)` (`crates/pdlang-control/src/control/queue.rs`): the box's `args` are f32 state cells, one
  per inlet, 0.0f at init; inlet 0 stores each float element i of a message in cell i (a bang stores nothing), then
  evaluates; a cold inlet stores a float and outputs nothing. Each evaluation is a `QE::Expr` of `Load`s of those cells,
  emitted where the message reaches it (`QSim::expr_q`, `crates/pdlang-control/src/control/ctlexpr.rs`): in hvcc mode split object j
  (expression n-1-j) is evaluated and output before split object j+1 is reached (an outlet fed back into a cold inlet
  reaches the later split objects: `tests/patches/ctlexpr/p138h_feedback.pd`); in libpd / pdlang mode
  the box takes Pd's semantics (§3.7). The IR
  (`emit_ctl_expr`, `crates/pdlang-codegen/src/lower/sigexpr.rs`) computes hvcc's C typing exactly as the fold (§3.4): ints, floats and
  doubles with the usual arithmetic conversions, comparisons / `!` / `&&` / `||` as ints, `if` in the common type, the
  libm float functions as `nobuiltin` calls to the target libm (the exact ones as LLVM intrinsics), `drem` as
  `remainder(double, double)`. Both arms of an `if`, `&&` or `||` are computed and one is selected (no arm has a side
  effect or an undefined value); the queue's reference machine computes the same with `cfold::eval_rt`.
* **Routing**: the static / timed paths refuse an `expr` they reach from a dispatch with the timed path's queue text,
  so the patch goes to the queue; a signal-coupled patch with a connected `expr` is not timed-eligible and takes the
  coupled queue entry (`c63_queue_entry`), which keeps its message-driven `sig~` cells (hvcc's `test-isnan.pd`).
* **Run-time undefined behaviour** (what C leaves undefined has no hvcc answer to match; each case gets one defined
  result, the same in the IR and the reference machine, and no gated row uses one): an int `+`, `-`, `*` or unary `-`
  wraps (two's complement); an int `/` or `%` by zero gives 0; `INT_MIN / -1` gives INT_MIN and `INT_MIN % -1` gives 0;
  a float -> int conversion (`$i`, `int()`, `fact`'s and `ldexp`'s argument) of a
  NaN or a value outside the int range gives INT_MIN (x86's `cvttss2si`); a shift count is taken mod 32. `fmaxf` /
  `fminf` are LLVM's `maxnum` / `minnum` (a +0 / -0 pair: the target's) and `copysignf` with a NaN sign source takes
  that NaN's sign bit (the target's). A NaN computed at run time is the target's, as in hvcc's C.
* **Refused, each named** (`EXPR_QUEUE_REFUSAL`, "the run-time control queue refuses this `expr`", then the construct):
  a variable-free subexpression the strict fold refuses (an int overflow, a conversion out of range, ...), an int `/` or
  `%` by a constant 0 and a shift by a constant count outside 0..31, whatever the other operand.
* **Measured**: the control `expr` rows (hvcc's vectors, the `p136` probes and the `n136` negative, the 8 `p138`
  probes: the `-hvcc` rows of `tests/cases/ctlexpr.mk`) and the `expr~` rows (the `-hvcc` rows of
  `tests/cases/sigexpr.mk`), each vs hvcc's own C, native, wasm32 and a thumbv7em link; no OWL library patch and no
  `tests/corpus/corpus.txt` row holds an `expr`.

### 3.7 Built (S8 step 4a): control `expr` with vanilla Pd's x_vexp semantics in libpd / pdlang mode

The oracle is vanilla Pd 0.56-5 (pure-data f009fd8d: `x_vexp.c`, `x_vexp.h`, `x_vexp_fun.c`, `x_vexp_if.c`) as the
image's `-ffast-math` x86-64 `/opt/libpd/lib/libpd.a` computes it; every rule is checked against that object code and a
probe. The parser (§3.2, `Profile::Control`)
is unchanged; `crates/pdlang-front/src/expr/pdfold.rs` evaluates its tree as Pd does, on the static fold (`Sim::expr_obj`) and, as
`QE::PdExpr`, on the run-time queue (`emit_pd_ctl_expr` in `crates/pdlang-codegen/src/lower/sigexpr.rs`; `pdfold::eval_rt` on the
reference machine). hvcc mode is unchanged (§3.4, §3.6).

* **Values and literals**: an `ET_INT` is a C `long` (64 bits on x86-64), an `ET_FLT` a `t_float`. A box's number atom
  reaches expr as `atom_string`'s `%g` (`2.0` is the int 2, `16777217` the float 1.67772e+07); inside a symbol atom an
  integer literal is an int unless `(int) strtof(s) != strtod(s)` (`atoif`). `$iN` is the inlet's float as a `long`
  (x86's `cvttss2si`: LONG_MIN for a NaN or out of range); an inlet has one type (`$f1` with `$i1`: Pd's syntax error).
* **Operators** (`EVAL`): `+ - * /` and the comparisons of two ints are `long` (wrapping), else float (the int converted);
  `/` by a zero divisor gives 0 (Pd posts "divide by zero detected" once per box: a console post, not a print).
  `% << >> & ^ | && ||` convert both operands to C `int` (a long's low 32 bits; a float truncated, INT_MIN out of range;
  EVAL's int-with-float case converts the int to float first), giving an int for two int operands, else its float; `%`
  by 0 gives 0, the shift count is masked to 5 bits, `&&` / `||` evaluate both sides. Unary `-` keeps the type, `!`
  gives 0 / 1 in the operand's type, `~` of a float is `~(long) f`. Pd has no unary `+`.
* **Floats compare as the fast-math build** (no parity test after `ucomiss`): a NaN is equal to anything (`==` 1, `!=`
  0, false as a condition: `!`, `if`, a divisor), and `< > <= >=` with a NaN are 0.
* **Functions** (`ex_funcs`): computed in double (`func((double) x)`) and returned as a float, except `int` / `abs` /
  `min` / `max` (an int for int arguments; `min` / `max` are `x > y ? y : x` / `x > y ? x : y` on doubles) and
  `isinf` / `isnan` / `finite`, which the fast-math build folds to the constants 0 / 0 / 1. `fact` is libpd's
  vectorised float product (four lanes `{n, n-1, n-2, n-3}`, reduced as `(l0 * l2) * (l1 * l3)`, then the n % 4 left),
  which differs from the sequential product for n = 15, 16, 18, 20, 21, 24, 26-30, 34. `if` evaluates one branch and
  keeps its type. On the queue both branches are computed and one selected; an `if` whose branches have different types
  is lowered only at the top of an expression (`PD_EXPR_IF_MIXED` elsewhere).
* **A signed-zero tie of `min` / `max`** is the one place the oracle's results are not Pd's C. Pd's macros
  (`src/x_vexp_fun.c` 556-557 at f009fd8d) give a tie's left operand for `min` and its right one for `max`, so Pd's C
  makes `max(0, -0)` -0, `min(0, -0)` 0, `min(-0, 0)` -0 and `max(-0, 0)` 0; the `-ffast-math` libpd.a compiles
  `ex_min` / `ex_max` to `minss` / `maxss`, which give the other operand, and prints 0, -0, 0, -0. pdlang keeps Pd's
  C, in every target (the IR is target-neutral, as for the libmvec ulp of §3.8), so these four prints differ from
  libpd's by the zero's sign only: the rows `pexz_static` (the static fold) and `pexz_queue` (the run-time queue) of
  `tests/cases/exprzero.mk` compare their traces by value (`trace-value`, -0 equal to 0) and their audio exactly.
* **Output** (`expr_bang`): expression n-1 is evaluated and output (outlet k = expression k), then expression n-2, which
  sees what that output fed back into a cold inlet; an int is output as its `t_float`.
* **Refused in the pd modes, each named, none naming hvcc**: `$s`, tables, strings, `=` stores, fexpr~'s variables
  (`PD_EXPR_NOT_BUILT`, the parser's hvcc texts rewritten by `pdfold::pd_parse_err`), `drem` (`PD_EXPR_NO_DREM`: not in
  Pd 0.56's table), unary `+` (`PD_EXPR_NO_UNARY_PLUS`), one inlet as `$f` and `$i` (`PD_EXPR_ONE_TYPE`), Pd's functions
  the grammar does not parse (`random`, `hypot`, `mtof` and the acoustic functions, the string and table functions:
  "unknown expr function"), and on the static fold an x86 `idiv` trap (`LONG_MIN / -1`, `INT_MIN % -1`; the queue
  gives LONG_MIN and 0). The class check (`expr_box`, mode-free) passes a box that hvcc's typing or Pd's accepts;
  `check_expr_boxes` checks it again in its patch's mode.
* **Measured** (the compliance test suite's `tests/cases/ctlexpr.mk`, in the `tests` leg of `full`; each row's audio
  bit-identical to libpd's, silent, and its print trace identical, a NaN equal to any NaN): hvcc's 47
  `tests/pd/control_expr` patches (`tests/patches/ctlexpr/ctlexpr-*.pd`) identical to libpd in both pd modes, from 37 at the
  first build (3 differed: test-finite, test-isinf, test-isnan, all three from the fast-math isinf / isnan / finite;
  7 were refused for an observable NaN); 24 of the 26 p139 probes (static and queue) identical; the two `p139k_dz`
  rows (`p139k_dz`, `p139qk_dz`) differ only by Pd's divide-by-zero console post (`trace-except`, `tests/deviations.tsv`).

### 3.8 Built (S8 step 4b): `expr~` with vanilla Pd's x_vexp semantics in libpd / pdlang mode

The oracle and its source are §3.7's; each rule is checked against its source line and the object code or a probe.
The box parses with `Profile::PdSignal` (Pd's one x_vexp grammar:
§3.2's control ladder and literals, with `$v`), over Pd's `%g` atoms; lowered per sample by
`sigexpr::eval_pd_sig_expr` (`Signal::Expr`'s `ExprSem::Pd`).

* **Scalar and vector.** `ex_eval`'s temporaries start untyped, so a subtree with no `$v` is a scalar computed exactly
  as control `expr` (§3.7: longs, Pd's typing): a constant one (no `$f` / `$i`) folded at plan time (`pdfold::eval`),
  one that reads a `$f` / `$i` computed by the pd-mode control `expr` emitter (`PEm`, the queue's) over the inlets'
  floats, once per block in Pd and here at each sample of the same value. A subtree with a `$v` is a vector of
  `t_float`: each operator / function works element by element in float, a scalar operand first converted to
  `t_float`, the int-converting operators `(int)` of each float, a comparison / `!` 0 or 1 as a float. An `if` with a
  scalar condition takes one branch and keeps its type: a constant condition is folded before lowering
  (`pd_simplify`), a `$f` / `$i` one tests the scalar as `ex_if` does (control expr's truth) and selects between the
  branches; a vector condition computes both and selects per element. At the top a scalar is broadcast as a `t_float`;
  `abs` / `min` / `max` of ints store `(t_float) func(double)` there, not the control `(int)`.
* **`$f` / `$i` inlets** (N > 1). Pd makes each a float-only proxy (`exprproxy_float`, `src/x_vexp_if.c` 125-145)
  that stores the float (`$i` its `long`, `ex_int = f`); `ex_eval` reads it as an `ET_FLT` / `ET_INT` scalar at each
  run of the DSP routine (`src/x_vexp.c` 1160-1188), an unfed one Pd's initial 0. `sigexpr::pd_sig_expr_inlets`
  (`lower/sigexpr/inlets.rs`) puts a `sig~ 0` in front of each inlet whose edges are all float messages, its edges
  moved into it (in a reblocked canvas its value cell, read at the region's run); the lowering reads the `sig~`'s
  sample as the `$f`, its `(long)` as the `$i`. Where every `$f` is a direct operand of a binary operator beside a
  `$v` and no `$i` is read, the box reads it as `$vN` (the same value). An `if` with a `$f` / `$i` condition whose
  branches are a scalar and a vector, or (inside a scalar subtree, below an operator) an int and a float, is built
  only where its value is converted to `t_float` (the top, an operand beside a vector): elsewhere Pd's type is the
  branch's, known only at run time (`EXPR_SIG_PD_IF_MIXED`).
* **The fast-math vector loops** (libpd.a `-ffast-math`, measured by probes): comparisons are `cmpps` (IEEE: ordered,
  `!=` unordered; a NaN element is unequal to itself), `!x` is `x == 0` ordered, a vector `if` condition is `!= 0`
  unordered (a NaN is true), `min` / `max` are `minps` / `maxps` (a NaN element gives the scalar operand; of two vectors
  min gives y, max x). The divide keeps the scalar `ucomiss` test (a NaN divisor gives 0). The one-argument
  transcendental functions are narrowed to the float function (`cbrtf`, `tanf`, ...); libpd's 4-wide loop body calls
  glibc's libmvec `_ZGVbN4v_<f>f`, which differs by an ulp on some inputs (not modelled: the target's scalar `<f>f`).
  `pow` / `atan2` stay double.
* **Outputs**: several expressions are all computed before any output is written (expr_perform's temporary buffers).
* **Refused in the pd modes, each named**: `$f1` / `$i1` (`EXPR_SIG_PD_MAIN_CONTROL`: Pd posts "first inlet of
  expr~/fexpr~ can only be a vector" and does not create the box), a signal or a non-float message into a `$f` / `$i`
  inlet (`EXPR_SIG_PD_CONTROL_INLET`), the mixed `if` above (`EXPR_SIG_PD_IF_MIXED`), a message other than a float into
  a `$v` inlet or one beside a signal (`EXPR_SIG_PD_MESSAGE_REFUSAL`), and §3.7's `$s` / tables / strings / `drem` /
  unary `+` / Pd's functions the grammar lacks / a constant scalar's `idiv` trap.
* **Measured** (the compliance test suite's `tests/cases/sigexpr.mk`, a leg of `full`; each row's patch with a `dac~`
  on every `expr~` outlet): of hvcc's 49 `signal_expr` test patches (test-var-types left out) and the 8 p141 probes,
  every print trace identical to libpd's in both pd modes but four (`tests/deviations.tsv`: test-cbrt and
  test-tan-atan-tanh-atanh, a libmvec ulp, `trace-value`; test-div and `p141f_dz`, Pd's divide-by-zero console post,
  `trace-except`), and every row's audio bit-identical (a NaN equal to any NaN) but five held by `snr` at 142-219 dB
  (test-cbrt, test-exp, test-expm1, test-log10, test-sqrt: ulp-level sample differences). `tests/cases/exprf.mk`: `$f2`
  in an `if` condition, a scalar subtree, `abs` / `cos` arguments, under unary `-` / `!`, `$i2` / `$i3` in an integer
  `/` and `%`, a mixed `if` beside a vector, at the root and in a `block~ 128` canvas, each from a loadbang and from a
  metro: every row's audio and trace identical to libpd's in both pd modes.

### 3.9 Built (S8 step 5): `fexpr~` with vanilla Pd's x_vexp semantics in libpd / pdlang mode

hvcc has no `fexpr~`: hvcc mode keeps the class refused (`unsupported object class 'fexpr~'`), and pdlang mode has no
`fexpr~` deviation (libpd mode's behaviour exactly). Each rule is checked against its Pd source line and a probe.
The box parses with `Profile::PdFexpr` (§3.8's grammar with `$xN` /
`$yN`, `$x` / `$y` for `$x1` / `$y1`, and an index `$xN[e]` / `$yN[e]`: `Ex::Var`'s `idx`; a `$v` is Pd's syntax error),
over Pd's `%g` atoms; `sigexpr::pd_fexpr_box` checks it and lowers every history leaf to a `$f` argument of control
`expr`'s emitter; `Signal::Fexpr` (one per outlet, the whole box in each) is computed once per sample by
`sigexpr::eval_pd_fexpr`.

* **Per sample, per expression.** `expr_perform` evaluates sample by sample, and per sample every expression in box
  order, each as ONE scalar `ex_eval`: control `expr`'s typing (§3.7: longs, Pd's int-converting operators, the fast-math
  NaN rules), its int or float result stored as a `t_float`. A one-argument transcendental function of a FLOAT argument
  is the float libm function (x_vexp_fun.o's `FUNC_EVAL_UNARY` ET_FLT path: `cbrtf`, `sinf`, ...; control `expr` keeps
  its double path); an int argument keeps the double function.
* **History.** `$xN` is the current input sample, `$yN` expression N's previous output; `$xN[k]` / `$yN[k]` read k
  samples back, from the current block or Pd's saved previous one (zero at start; `cal_sigidx`). With Pd's 64-sample
  vector and an integer -64 <= k <= 0 (`$x`) or -64 <= k <= -1 (`$y`) that is a continuous delay, so each box keeps a ring
  of the depth it reads per `$x` inlet and `$y` expression read (`FilterKind::PdFexpr`: one slot, zeroed at init, in
  both ABIs: docs/STATE-ABI.md), read at the sample's start and written after its expressions. The index is folded at
  plan time with Pd's rules (`-(1+1)` is -2; an integral float index is its integer).
* **Fractional and run-time indices** (`FxLeaf`, x_vexp.c:1668-1822). `eval_sigidx` splits the index value fi into
  `i = (int) fi` (truncation, x86's `cvttss2si`; a long index's low 32 bits) and `rem_i = fi - i`; an `$x` index above 0
  reads index 0, a `$y` index of 0 or above index -1 with `rem_i` kept. With idx the sample's position in Pd's 64-sample
  block, `cal_sigidx` reads, for `i + idx > -64`, the value a = `-i` samples back and, when `rem_i` is not 0 (a NaN
  counts as 0: libpd's `comiss` / `je`), `a + rem_i * (a - b)` with b one sample older, in binary32 (libpd's subss,
  mulss, addss); for `i + idx <= -64` (out of bound) the previous block's first sample, `idx + 64` back, unblended.
  The current sample of a `$y` (`-i` = 0, an index in (-1, 0)) is Pd's `exp_tmpres` slot: this sample's result for an
  earlier expression of the box, the one of 64 samples back for this or a later one. A constant fractional index in
  (-64, 0) (`$x`) or (-64, -1) (`$y`) is two ring reads and the blend (`FxLeaf::Frac`, no new state). An index that
  reads a variable (`$x1[-$x2]`, `$y1[-1-$x2]`) is evaluated at every sample with control `expr`'s typing
  (`FxLeaf::Run`, `sigexpr::pd_fexpr_run`): its box's rings are 128 deep (Pd's current and previous blocks: a read
  reaches at most 127 samples back) and its slot keeps the block position, as `x1_zero` does; a `$x1` of a box whose
  inlet 1 a bare `$y` types (Pd never saves its block) reads 0 before the block start, the out-of-bound read too. The
  expressions of such a box are computed in order with each leaf just before the first expression reading it. A box
  with constant indices only keeps its IR. Pd's console post when a run-time index leaves the history ("input vector
  index > 0", "input vector index < -VectorSize", "bad output index", once until the next DSP start) is not made:
  each such box gets the `fexpr-run-time-index` warning (docs/CLI.md "Warnings").
* **Floats into inlets** (`lower/sigexpr/inlets.rs`, `pd_fexpr_box`). A float into a `$x` inlet, the main one included,
  is the inlet's scalar (`CLASS_MAINSIGNALIN`, `inlet_new(..., &s_signal, &s_signal)`: x_vexp_if.c 392-399, 895), copied
  into its vector at every block; a `$fN` / `$iN` (N > 1) inlet is a float-only proxy (372-378) storing the float as
  `ex_flt` or the `long` `ex_int` (a C conversion toward zero; 134-146), 0 until one arrives (330), which `ex_eval`
  reads at every sample as an ET_FLT / ET_INT scalar (x_vexp.c 1160-1188). Either way the box reads the float at every
  sample of each block after it arrives: each inlet whose edges are all float-only messages gets a `sig~ 0` in front of
  it (the pass `expr~` uses, before every check), and a `$fN` / `$iN` is the history leaf `$xN` 0 samples back, read
  with its own kind (an `$i` argument is control `expr`'s `long`, so `$i2 / 2` stays a long division; `int($x2)` would
  not: Pd's `int` of a float stays a float). An unfed `$f` / `$i` inlet reads the zero vector. The box text is unchanged.
* **The left inlet's `stop`, `start` and `clear`** (`src/x_vexp_if.c` `expr_stop` / `expr_start` 657-669,
  `fexpr_tilde_clear` 788-804): a message box of one bare `stop`, `start` or `clear` into the left inlet is Pd's
  method, at load (the static schedule) or from the run-time queue. The control crate's `desugar::pd_sigmeth_inlets`
  re-points the box into carrier `sig~`s past the box's inlets (as a filter's `clear`): `FxStop`, the stop flag
  (`stop` 1, `start` 0), and `FxClear`, a count of the `clear`s. While the flag is set `eval_pd_fexpr` outputs 0 and
  keeps every ring word, the ring position and the block position, as Pd's `expr_perform` returns before it
  computes or saves anything; `start` resumes from that history. A new count zeroes every ring (Pd's previous-block
  buffers of the outputs and the signal inlets); the slot then has one more word, the count last applied. Pd changes
  either between DSP ticks and checks the flag once per 64-sample block, so the carriers read at every sample are the
  same thing. One reading differs: a run-time `$y` index of the current sample in a later expression reads Pd's
  `exp_tmpres`, which `clear` does not zero, while the ring it reads here is zeroed (no suite row reaches it).
  Measured: `tests/cases/fxmeth.mk` (`stop` at load, `stop` / `start` and `clear` from a metro) and `fxctl_clear`
  (a host-fired `clear`), audio and trace exact vs libpd in both pd modes.
* **`clear x#` / `clear y#` and `set`** (`fexpr_tilde_clear` 788-853, `fexpr_tilde_set` 686-781): a message box of
  one message of constant atoms into the left inlet, `clear x#`, `clear y#` (`x` / `y` alone is 1), `set v1 v2 ...`
  (expression i's `$y[-1]` = v(i+1)), `set x# v1 v2 ...` or `set y# v1 v2 ...` (`$x#` / `$y#` 1, 2, ... samples back
  = v1, v2, ...), is Pd's method; `expr::boxes::pd_fexpr_meth` reads it (a value that is no float atom is 0, as
  `atom_getfloatarg` reads it) and a bare `set` does nothing, as Pd's returns at once. Each distinct method gets a
  count carrier of its own, `FxAct(k)`, past the two above (in the order of the boxes' first edges); the values stay
  in the box, and the lowering reads them from the box wired into the carrier. When a count changes, at a tick's first
  sample, `eval_pd_fexpr` (`pd_fexpr_act`) writes that method into the rings: Pd's previous-block buffer of a vector
  is the ring's last 64 samples there, so `clear` zeroes the vector's ring and `set`'s value i (Pd's
  `p[vsize - 1 - i]`) is the ring word i + 1 samples back. A vector the box never reads back has no ring and a value
  further back than the ring is never read: neither is written. Methods that arrive in one tick apply in carrier
  order (bare `clear` first, then each `FxAct`), not in Pd's arrival order: only two methods on one vector in one
  tick can tell. Each count has a slot word, the count last applied. Measured: `fxmeth_clearxy` (`clear y1` and
  `clear x` from two metros), `fxmeth_set` (`set v1 v2` at load and `set y1 ...` from a metro into a two-expression
  box) and `fxmeth_setx` (`set x1 1 2 3` at load, the static schedule), audio and trace exact vs libpd in both pd
  modes.
* **Refused in the pd modes, each named**: a constant index outside the range above, integral or fractional
  (`FEXPR_PD_INDEX_RANGE`: Pd posts and substitutes), a constant `$y` index in (-1, 0) (`FEXPR_PD_Y_INDEX_CURRENT`: Pd
  blends the current slot, which a run-time index reads as above), `$yN` above the expression count
  (`FEXPR_PD_Y_RANGE`: Pd reads 0), a `$f` / `$i` inlet the box also reads as `$x` or `$y` of the same number, or that a
  signal or a message other than a float reaches (`FEXPR_PD_CONTROL_INLET`), `$v` (`expr::FEXPR_NO_V`), a method Pd
  only posts about and ignores (`FEXPR_PD_METHOD_REFUSAL`, naming the message and Pd's post: `clear` with more than one
  argument or a float or a name other than `x` / `y` [digits], a vector number of 0 or one Pd reads with `atoi` from
  other text, `x#` on an inlet that takes no signal, `y#` past the expressions, `set x#` / `set y#` with no value or
  more than 64, `set v...` with more values than expressions), every other message connection: a method with a `$`
  argument, any other box or source of a method (a `stop` from a receive, a box of several messages), a bang, a symbol
  or a list, and a float into an inlet that also takes a signal (`FEXPR_PD_MESSAGE_REFUSAL`), and §3.7's `$s` /
  tables / strings / `drem` / unary `+`.
* **Measured** (the compliance test suite's `tests/cases/fexpr.mk` and `tests/cases/fxidx.mk`, run by `ci/run.sh
  tests`, a gated leg of `full`): the 19 p142-p144 patches' audio bit-identical to libpd in both pd modes, 18 traces
  identical; `p142c_x64`'s trace differs only by the console posts Pd's `cal_sigidx` makes for index -64 (its value is
  right; `tests/deviations.tsv`). The 4 fxidx patches (constant fractional indices; run-time indices in range, with
  inlet 1 typed by a bare `$y`, and leaving the history: an `$x` below -64 and above 0, a `$y` below -64, at 0 and
  above, and in (-1, 0)) bit-identical in both pd modes, the in-range traces identical and `fxidx_oob`'s differing
  only by Pd's posts; `lower/fxidx_tests.rs` checks each rule against `cal_sigidx` written out over Pd's buffers.
  `tests/cases/fxctl.mk`: 5 patches of floats into inlets (`$f2` and `$i3` from receives beside a `$y` box, floats into
  `$x` inlets, the main one included, and into a box reading its own `$y`, unfed `$f` / `$i`, `$i` of positive and
  negative values and one past the int range in long division and modulo, a loadbang-fed `$f`) audio bit-identical and
  traces identical in both pd modes; a `clear` stays a `refused` row.

## 4. Migration plan (each step separately proven; the standing gate everywhere)

Standing gate for every step: `ci/run.sh full` EXIT 0; no sweep row loses its parity result; `--compare-bin` vs the step's
base on `corpus.txt` / `corpus-errors.txt` / `corpus-negative.txt` with every differing file PREDICTED (by this inventory)
and explained, refs re-baselined deliberately and only where the IR change is explained and no worse (instruction count,
bench).

| step | what | gate (beyond the standing one) | unlocks |
|---|---|---|---|
| S1 (done) | `pdlex` tokenizer + this design | 0 panics over 764 files; = Python port per file; differential vs pdparse explained | — |
| S2 (done) | tree parser `PdFile` + `to_patch(Compat::Pdparse)`, NOT wired in | `to_patch == parse_patch` (struct equality) on all reachable files (765: 0 different), D1–D3 reproduced (6 / 2 / 112) | — |
| S3 (done) | switch the binary (`main.rs`, its only parse) to the tree front end in `Compat::Pdparse` | compare-bin **0 differing** on the 3 corpora (2388 / 768 / 336); `full` EXIT 0 | positions available for diagnostics |
| S4 (done) | hvcc ordinal rule + escaped spaces (fix D1, D2) as production; user-abstraction guard | predicted set committed first; compare-bin 0; Hvcc ≠ Pdparse on exactly the 8 carriers; = hvcc's reading 8 / 8 | test_subpatch MATCH; prerequisite for test_route, test_float, test_dollar_arg, test_loadbang, test_declare |
| S5 (done for signal sub-patches; see §2.14) | signal sub-patch flattening (`inlet~` / `outlet~` in `pd` sub-canvases, nested; signal user abstractions fall out) | predicted set first; compare-bin 0 / 0 / 0, rc scan 0; Hvcc ≠ Pdparse on the 8 D1/D2 + 2 S5 carriers; probes MATCH | j48, 5 own probes + 4 sweep rows MATCH; hvcc's fire patches reach their control blockers. LEFT: arrays / `#X coords` / graphs in sub-canvases (root-only `~` + control sub-patches: §2.18; §2.19) |
| S6 part 1 (done) | user abstractions (local dir, `declare -path`, hvcc order §2.3), `$0` counter and `$N` substitution (§2.4), inlined + flattened (control only) | predicted set first; compare-bin 0; vectors MATCH 7/7 + ARM; shadowing probe (local `mtof.pd`) as hvcc | MEASURED: test_declare, test_local_search, test_dollar_arg, test_route MATCH; test_loadbang / test_top_level_dollar_args / test_variable_args wait on `control.rs` |
| S6 part 2 | signal abstractions (needs S5), `@hv_arg` defaults, `floatatom` via its abstraction, lifting the `DOLLAR_HELD` hold | as S6 part 1 | test_list_store2, signal_expr / signal_cyclone tests (`t_delays*`), guerilla |
| S7 | clang-style diagnostics from the tree's positions (`-fdiagnostics-format=json`) | DevX suite baseline first | DevX scenarios |
| S8 (done: step 1 §3.4, step 2 §3.5, step 3 §3.6, step 4 §3.7 / §3.8, step 5 §3.9) | `expr` / `expr~` parser of §3 + lowering; `fexpr~` only beyond hvcc parity. Step 1: the parser (both profiles) and control `expr` on the static schedule in hvcc mode (the pd modes keep hvcc's rule); step 2 `expr~`, step 3 the run-time queue, step 4 Pd's semantics in the pd modes, step 5 `fexpr~` | `test_control_expr.py` / `test_signal_expr.py` vectors under the SNR oracle; step 1: `ci/run.sh ctlexpr` 40 of 47 | 76 + 79 corpus boxes (all parse) |

The unlock column is the expected prerequisite set read from each vector's constructs (inventory carriers); whether a vector
then MATCHES is measured when that step runs, not claimed here.

## 5. Honest limits

* The OwlProgram set is 3 files (`TestPatches/HeavyTest`, `owl-patches/MyPatches/{template,witch-template}`); the other
  OwlProgram `.pd` files live in its hvcc fork (`Tools/hvcc/`), which is not the patch set and was not scanned.
* The differential compares the record / atom split through `pdparse`'s PUBLIC `Patch` (its record splitter is private):
  names, args, message bodies, edges, ignored-record counts per node — not placeholder records' own tokens, which pdparse
  discards.
* Pd quotes are from Pd `master` 75381de (2026-10-29), not a pinned Pd release; `binbuf_text` has been stable for years but
  a later Pd could differ.
* Part 2 has the tree, `Compat::Pdparse` (S2), `Compat::Hvcc` (S4, shipping) and
  the abstraction loader (S6 part 1); Part 3's `expr` parser is built (§3.4-§3.9). The loader resolves paths relative to the path as given on the
  command line (hvcc joins a relative `-path` onto `search_paths[0]` a second time, so with a RELATIVE root path hvcc's own
  declare lookup goes wrong — pdlang uses the root's directory once); a `ParseError` from the inlined (virtual) text carries
  virtual record numbers (none seen); `HVCC_LIB_COST` is valid for the pinned hvcc only (regenerate with `gen_libcost.py`
  on a new pin); `@hv_arg` abstractions are refused unless their defaults are root-canvas optional `int`s (a SIGNAL abstraction is inlined where the S5 rule
  holds, §2.14; a GOP one too, §2.15, and an array one, §2.19). `Compat::Hvcc`'s escaped-space rule is applied to the trimmed record
  text, so a record ending in `\ ` (0 in the corpus) loses that space as before. The S2 proof covers the files the container mounts; the 3 OwlProgram files were
  not run through it (§0's tokenizer run read a scratch snapshot of them).
