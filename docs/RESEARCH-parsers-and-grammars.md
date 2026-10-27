# pdlang — Research note: grammars (Pd patch + expr) and the Rust/LLVM parser-engine landscape

> **Status:** research note, grounded. Feeds **Phase 3** (the `.pd` patch parser,
> G3's parser half) and **Phase 5** (the `expr`/`expr~`/`fexpr~` language, D26).
> **Provenance:** the two grammars below are extracted from the reference compiler
> (hvcc) source read directly on 2026-10-27, not from memory —
> `hvcc/interpreters/pd2hv/PdParser.py` for the `.pd` format and
> `hvcc/generators/ir2c/expr/expr_arpeggio_grammar.py` for expr. The engine survey
> is from a web search of the current Rust/LLVM crate landscape (same date); crate
> facts there are a point-in-time snapshot to be re-confirmed at implementation.
> **Honesty (C6):** where the reference grammar itself is loose or marked "TODO",
> this note says so rather than inventing precision.

---

## Part A — The `.pd` patch file grammar (Phase 3)

### A.1 How the format actually works (from `PdParser.py`)

A `.pd` file is a flat, line-oriented list of **records**. Each record:
- is terminated by a semicolon `;` (records may span physical lines; parsing
  joins on `;`, then strips `\r\n` for CRLF),
- is split into tokens on **non-escaped spaces** — the regex is
  `(?<!\\)\ ` (a space not preceded by a backslash); an escaped space `\ `
  is then un-escaped back to a literal space within a token,
- begins with a **chunk type**: `#N` (new canvas), `#X` (a canvas item / connection),
  or `#A` (array data rows),
- uses `\$N` for abstraction/graph argument references (resolved at instantiation;
  `$0` -> a unique per-instance id),
- a multi-expression object arg list is split further on escaped semicolons `\;`
  (this is how one `expr` box carries several expressions — see Part B).

A file **must** begin with `#N canvas`. Canvases nest: each `#N canvas` opens a
(sub)graph and the matching `#X restore` closes it (the parser tracks depth with a
canvas counter). `#X restore ... @hv_obj NAME ARGS` is hvcc's mechanism for turning
a subpatch into a Heavy object — pdlang does not need the `@hv_obj` extension for
parity with plain Pd, but must not choke on it.

### A.2 EBNF (grounded; ISO-EBNF style)

> Faithful to what `pd2hv` actually consumes. Fields marked `(* loose *)` are
> positional numbers the reference parser reads by index without a strict
> sub-grammar; pdlang should accept them positionally too.

```ebnf
(* ---- structure ---- *)
patch          = canvas-record , { record } ;
record         = ( canvas-record
                 | obj-record | msg-record | text-record
                 | floatatom-record | symbolatom-record
                 | connect-record | restore-record | coords-record
                 | array-decl-record | array-data-record
                 | other-record ) , ";" , newline ;

(* ---- lexical ---- *)
token-sep      = ? one or more spaces NOT preceded by '\' ? ;
token          = { any-char - unescaped-space - ";" } ;   (* '\ ' is a literal space in a token *)
int            = [ "-" ] , digit , { digit } ;
float          = [ "-" ] , digit , { digit } , [ "." , { digit } ] ;  (* (* loose *) hvcc TODO: exponent/hex not covered *)
word           = token ;
dollar-arg     = "\\$" , digit , { digit } ;               (* abstraction arg; $0 = instance id *)

(* ---- chunk records ---- *)
canvas-record     = "#N" , "canvas" , int , int , int , int , [ word , [ int ] ] ;
                    (* x y w h [name fontsize]; opens a (sub)canvas *)
restore-record    = "#X" , "restore" , [ int , int ] , [ "pd" , word ]
                    | "#X" , "restore" , int , int , "@hv_obj" , word , { word } ; (* hvcc ext *)

obj-record        = "#X" , "obj" , int , int , [ obj-type , { obj-arg } ] ;
                    (* x y [class args...]; empty obj = placeholder *)
msg-record        = "#X" , "msg" , int , int , { msg-token } ;      (* message box *)
text-record       = "#X" , "text" , int , int , { word } ;         (* comment *)
floatatom-record  = "#X" , "floatatom" , int , int , { word } ;    (* number box: x y width ... *)
symbolatom-record = "#X" , "symbolatom" , int , int , { word } ;   (* (* unsupported by hvcc *) *)
connect-record    = "#X" , "connect" , src-obj , src-outlet , dst-obj , dst-inlet ;
coords-record     = "#X" , "coords" , { number } ;                 (* graph coords; (* loose *) *)
array-decl-record = "#X" , "array" , word , int , word , { word } ; (* name size type ... *)
array-data-record = "#A" , ( "set" | int ) , { number } ;          (* table rows *)
other-record      = "#X" , word , { word } ;                       (* tolerate/ignore unknowns *)

obj-type       = word ;        (* e.g. "osc~", "*~", "expr~", "lop~" *)
obj-arg        = word | float | int | dollar-arg ;
msg-token      = word | float | int | dollar-arg | "\\;" | "\\," ;  (* msgs embed ; and , escaped *)
src-obj        = int ;  src-outlet = int ;  dst-obj = int ;  dst-inlet = int ;
number         = float | int ;
```

Objects are referenced in `connect` by their **declaration order index** (0-based,
counting only object-creating records in that canvas) — not by name. pdlang's
parser must keep the same ordinal counter `pd2hv` does, or connections mis-wire.

### A.3 What pdlang's Phase-3 patch parser must do beyond the grammar

- Resolve `$N` abstraction args and `$0` instance ids (hvcc does this in a second
  pass, `__resolve_object_args`).
- Maintain the 0-based per-canvas object ordinal for `connect` resolution.
- Build the object/connection graph that the IR emitter consumes — the same graph
  the osc~ slice currently hand-constructs (so Slice 0/1 are the parser's first
  golden outputs: parse `test-osc.pd`, assert the graph equals the hand-built one).
- Tolerate records it doesn't implement yet (comments, GUI props) without failing.

---

## Part B — The `expr` / `expr~` / `fexpr~` grammar (Phase 5, D26)

### B.1 Ground truth (from `expr_arpeggio_grammar.py`)

expr is a full C-style expression language. The reference grammar is a clean PEG
with a complete precedence ladder and typed variable slots. Operator precedence,
lowest-binding first:

`|| -> && -> | -> ^ -> & -> ==,!= -> <=,>= -> <,> -> <<,>> -> +,- -> *,/,% -> unary(-,~,!) -> primary`

Variables are `$` + type + 1-based index: `$f` float, `$i` int, `$s` symbol,
`$v` signal vector (the per-sample signal inlet for `expr~`/`fexpr~`). Functions
take 1–3 args. The function names recognised in source (exact list, ~53):

```
acos acosh asin asinh atan atan2 atanh cbrt ceil copysign cos cosh drem erf erfc
exp expm1 fact finite float floor fmod if imodf int isinf isnan ldexp ln log
log10 log1p max min modf pow remainder rint round sin sinh size sqrt sum tan tanh
trunc  (+ a few hvcc-internal: rt, yint, s)
```

`fexpr~` additionally allows **indexed history** `$x1[-1]`, `$y1[-1]` (previous
input/output samples) — a per-sample **feedback recurrence**, so it cannot be
block-vectorised; it lowers to a serial per-sample loop (like `biquad~`/`rpole~`).

### B.2 EBNF (grounded; faithful to the PEG precedence ladder)

```ebnf
expr        = lor ;
lor         = land ,  { "||" , land } ;
land        = bor  ,  { "&&" , bor  } ;
bor         = xor  ,  { "|"  , xor  } ;
xor         = band ,  { "^"  , band } ;
band        = eq   ,  { "&"  , eq   } ;
eq          = cmp  ,  { ( "==" | "!=" ) , cmp } ;
cmp         = shift , { ( "<=" | ">=" | "<" | ">" ) , shift } ;
shift       = add  ,  { ( "<<" | ">>" ) , add } ;
add         = mul  ,  { ( "+" | "-" ) , mul } ;          (* RtoL assoc in ref *)
mul         = unary , { ( "*" | "/" | "%" ) , unary } ;
unary       = ( "-" | "~" | "!" ) , unary | primary ;    (* RtoL *)
primary     = number | variable | funccall | group ;
group       = "(" , expr , ")" ;

variable    = "$" , ( "f" | "i" | "s" | "v" ) , digit , { digit }        (* expr / expr~ *)
            | "$" , ( "x" | "y" ) , digit , { digit } , "[" , int , "]" ; (* fexpr~ history *)
funccall    = func-name , "(" , expr , [ "," , expr , [ "," , expr ] ] , ")" ;
number      = float | int ;
float       = digit , { digit } , "." , digit , { digit } ;  (* (* loose *) ref TODO: no exponent/hex yet *)
int         = digit , { digit } ;
func-name   = "acos" | "acosh" | "..." | "trunc" ;           (* the ~53-name set above *)
digit       = "0".."9" ;
```

A single `expr`/`expr~` box may hold **multiple** `\;`-separated expressions, one
per outlet — `PdParser` splits a box's arg string on `\;` and emits one logical
expr object per expression. The highest `$fN/$iN/$vN` index across all expressions
in the box sets the inlet count.

### B.3 What Phase 5's expr compiler must do (D26 — native, NOT hvcc integration)

1. Lex + parse the grammar above to an AST (engine choice: Part C).
2. Resolve typed slots to inlets (`$v` = signal vector inlet; `$f/$i` = control).
3. Lower AST -> **inkwell LLVM IR**: scalar ops for `expr`/control-`expr`; per-sample
   vector ops for `expr~`; serial recurrence for `fexpr~` history refs.
   Transcendentals -> LLVM intrinsics or vector-libm bitcode, under opt-in-per-kernel
   fast-math + SNR parity (C2/G1) — exactly the osc~ recipe, one layer down.
4. Parity-gate against hvcc's `tests/test_signal_expr.py` / `test_control_expr.py`.

---

## Part C — Rust/LLVM parser-engine survey (Phase 5 research-spike seed; also informs Phase 3)

### C.1 The decisive split

Two different jobs; keep them separate:
- **Parsing** (text -> AST): mature Rust crate ecosystem, many good options.
- **Lowering** (AST -> LLVM IR): there is **no off-the-shelf "expr -> LLVM IR" crate**
  that fits a DSP signal kernel. Every Rust *expression-evaluator* crate surveyed
  (`fasteval`, `evalexpr`, `evalx`/`eval`, `rhai`) is an **interpreter/VM** — it
  evaluates values at runtime, it does **not** emit LLVM IR. **Conclusion: the IR
  emitter is hand-written against inkwell regardless of parser choice.** This is not
  a gap to fill with a dependency; it is the osc~-proven path and the real work.

### C.2 Parsing-layer options (for BOTH the `.pd` patch grammar and the expr grammar)

| Crate | Kind | Precedence | Fit here | Notes |
|---|---|---|---|---|
| **`pest`** | PEG, external `.pest` grammar | PrattParser helper | **already a pdlang dependency** | Grammar-in-a-file is close to hvcc's Arpeggio PEG -> cheapest port of the expr grammar; good errors. Strong default. |
| **`lalrpop`** | LR(1) generator | built-in precedence | good for `.pd`/expr | Build-step codegen; very fast parsers; steeper setup. |
| **`chumsky`** | parser combinators | yes (combinator) | good, ergonomic | Excellent error recovery; pure-Rust, no build step. Popular for languages. |
| **`rust-peg`/`peg`** | PEG macro | yes | viable | Concise in-source PEG. |
| **`nom`/`winnow`** | byte/char combinators | manual | best for the `.pd` **lexer** | Great for the line/token/escape rules of the `.pd` format; lower-level for expr. |
| hand-written **Pratt** | — | the canonical method | always viable fallback | Pratt / precedence-climbing is *the* textbook approach for exactly this operator grammar; ~200 lines, zero deps. |

### C.3 Lowering-layer options (AST -> IR)

| Option | Verdict |
|---|---|
| **`inkwell`** (LLVM 11, already in pdlang) | **The path.** osc~ already lowers a hand-built AST to real IR through it. expr reuses the same builder patterns. |
| `irvm` / safe-IR wrappers | Safer-API alternatives to inkwell, but a dependency/LLVM-version risk; not worth switching mid-project. Note for Phase 4+ only. |
| LLVM **Kaleidoscope** tutorial pattern | The canonical reference for "expression language -> IR"; the spike should mirror its structure. |
| expr-evaluator crates (`fasteval` etc.) | **Rejected** — interpret, don't emit IR. Wrong tool for a compiled signal kernel. |

### C.4 Recommendation the spike should VALIDATE (not assume)

- **Parser:** start with **`pest`** for the expr grammar (lowest-friction port of
  hvcc's PEG, already a dependency), with a **hand-written Pratt parser** as the
  fallback if `pest`'s precedence handling or error quality disappoints. For the
  `.pd` patch format, a small **`nom`/`winnow` or hand-written** line/record lexer
  fits its flat, escape-sensitive line format better than a full PEG.
- **Lowerer:** hand-written **inkwell** emitter, osc~ recipe. No evaluator crate.
- **De-risk order (mirrors the project's slice-first discipline):** prove
  `expr "$f1 * 2"` (scalar control) -> `expr~ "$v1 * $v1"` (vector signal) ->
  `fexpr~ "$x1[-1]"` (feedback) — each parity-gated against hvcc before the next.

### C.5 Open questions for the spike to answer with evidence

1. Does `pest`'s `PrattParser` reproduce hvcc's exact precedence/associativity
   (esp. the RtoL `+`/`-` and unary) without surprises? If not, hand-write Pratt.
2. Exponent/hex/edge number syntax: hvcc's grammar marks these TODO — decide
   whether pdlang matches hvcc's (limited) behaviour or extends, and parity-test it.
3. `fexpr~` history-buffer semantics vs hvcc's SIMD handling — confirm the serial
   lowering clusters, since vectorising a feedback expr changes results.
4. Licensing/maintenance re-check of the chosen crates at implementation time
   (versions in this note are a 2026-10-27 snapshot).
