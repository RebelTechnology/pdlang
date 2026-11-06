# B-OP6 — full text moved verbatim from docs/BACKLOG.md (judge cycle 88, BACKLOG size cap)

- **B-OP6 — per-object form inventory: drive objects to Parser `full` (operator, 2026-10-30; Phase 3).**
  *Why:* STATUS has 0 objects with Parser `full` (every form hvcc accepts). Forms are lowered only as tested patches need
  them and every other form is refused; refusals are found one at a time (B25, B58, the cyclone creation-arg items), so
  nothing tells us what is still missing and the column cannot move. Phase 3 is not complete without this: arbitrary user
  patches must compile, not just the corpus.
  *What:* (1) for each object, inventory every form hvcc accepts, from hvcc's sources, never from memory (C6):
  `core/hv2ir/HLang*.py`, its `libs/pd` / Heavy abstraction and its C object — creation-arg shapes and defaults, inlet
  count, and every message each inlet takes (`set`, `clear`, lists, bang, symbol, ...), plus what hvcc ignores or warns on.
  Record it as one form table per object in `docs/FORMS.md` (or `harness/forms/`), each row citing the hvcc file:line.
  (2) one generated probe per form (control vector or signal row) under the existing SNR / trace oracle; each form is
  either lowered and MATCHING hvcc, or knowingly refused with a BACKLOG reference. (3) the judge sets an object's
  Parser cell to `full` only when every row of its table is lowered and matching (the probe set gated in `ci/run.sh`).
  *Order:* small, common objects first (`osc~`, `phasor~`, `*~`/`+~`, `lop~`, `line~`, `delay`, `metro`, `float`,
  `pack`/`unpack`, `route`/`select`), one batch of objects per cycle; it may share a cycle with B-OP5 work.
  *Not:* the `expr` family (Phase 5). Lower only forms hvcc accepts for now, but give each table a vanilla Pd
  column (left empty until Phase 6) so the same inventory later drives G6 (D-OP4).
  *Urgent if:* B-OP5 lands, or a real patch is refused on a form of an object already marked `subset`.
  *(Batch 1 scheduled cycle 70 beside B-OP5 step 6, disjoint files: judge 69, G6 / D-OP4 make the inventory the path to Parser `full`.)*
  *(Batch 1 DONE cycle 70, batch 2 DONE cycle 71 (5 objects `full`, gate wired in `full`); batch 3 DONE cycle 72 (0 objects `full`;
  refused → B82-B84, B78); batch 4 DONE cycle 73 (`bang`, `print` `full`; refused → B78); batch 5 DONE cycle 74 (0 `full`, 0 MISMATCH; refused → B78;
  hvcc-vs-vanilla notes for Phase 6 in `progress/fragments/w2-forms5.md`); batch 6 DONE cycle 75 (240 forms, 196 MATCH, 0 MISMATCH, 0 `full`; refused -> B78 BF-5 / BF-7 / BF-19, szero -> B41); batch 7
  DONE cycle 76 (232 forms, 189 MATCH, 0 MISMATCH, 0 `full`; refused -> B78 BF-5 / 7 / 19 / 20 / 21); batch 8 DONE
  cycle 77 (control unops, 259 forms, 182 MATCH, 53 refused, 0 MISMATCH, 0 `full`; refused -> B78 BF-7 / BF-19); batch 9 (control
  conversions + makenote / stripnote) DONE cycle 78; batch 10 (signal arithmetic) DONE cycle 79, 219 forms, 0 MISMATCH, 0 `full`;
  batch 11 (signal unary / conversion) DONE cycle 80, 166 forms, 2 MISMATCH (ARM check only, B89), 0 `full`; batch 12
  (signal filters) DONE cycle 81, 156 forms, 1 wrong output (B90) + 13 ARM-check-only (B89 (b)), 0 `full`. Batch 13 (delay lines,
  buses, `vcf~`, `samphold~`) SCHEDULED cycle 82.)*
  *Links:* docs/STATUS.md legend + Rollup; GOALS G1; R26; B-OP3.
