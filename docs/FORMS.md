# pdlang — form inventory (BACKLOG B-OP6)

This page, outside its last section, and the per-object tables `harness/forms/<name>.md` / `.tsv` are the recorded
results of the 19 forms batches: what each batch measured, at the commit that ran it. Nothing runs the batches any
more, and no gate reads these tables (`ci/where.sh` prints an object's table); do not edit them by hand. Each batch
probed every form of its objects (a probe each in `harness/forms/probes/`, gone since: the 48 that unit tests read
are in `crates/*/testdata/forms-probes/probes/`) in pdlang and in hvcc, and wrote its rows from the
measured results (`harness/testdata/forms<N>-cycle<M>/results.json`) and from hvcc source quotes, each quote an id
`Qxx` (`hvcc_quotes.txt`), `Rxx` (`hvcc_quotes2.txt`), ..., `Cxx` (`hvcc_quotes19.txt`) that the rows cite. The
batches' scripts (`forms.py`, `forms2.py` ... `forms19.py`, their `run_forms*.py` runners and `quotes*.py`), the
quotes, their probes and results are in history at 3539ec72: `git show 3539ec72:harness/forms/forms13.py`, `git
ls-tree -r --name-only 3539ec72 harness/forms harness/testdata/forms1-cycle70`. Each probe that reaches a line of
pdlang the compliance suite's rows did not reach was moved into the suite as a row; the passing sig, ctl and MIDI
rows had already moved (the `hvfsig-`, `hvfctl-` and `hvfmidi-` rows, below).

Classes: `lowered, MATCH` (pdlang compiles it and matches hvcc: sig rows natM/natC vs native hvcc and
wasmM/wasmC vs emcc hvcc at inf or >= 90 dB, ARM links; ctl rows line-exact vs the golden AND hvcc native, wasm vs
emcc; par rows (batch 4, `random` from the build seed) the same through `param_vectors.py --probe` with hvcc's
seed pinned), `refused` (pdlang refuses it; its exact diagnostic), `MISMATCH` (pdlang compiles it and differs),
`hvcc rejects` (hvcc itself errors, in pd2hv/hv2ir, in compiling its own C or in running it -- batch 13: a
render that does not finish within the runner's timeout), `not run` (no probe, or hvcc did not reproduce the
golden, or hvcc native and emcc disagree; reason given). The per-form `vanilla` column is empty (filled in Phase 6, G6); the inventory of vanilla Pd 0.56-5's built-in objects, with pdlang's result per mode, is the section "Vanilla Pd 0.56-5 objects" at the end of this page.
Rows tagged `libm` (batch 4 mtof, batch 5 pow: powf, batch 7 atan2: atan2f, batch 8 sin cos tan atan exp log,
batch 9 ftom powtodb rmstodb: logf, dbtopow dbtorms: powf, batch 10 max~ min~ clip~: fmaxf / fminf, wrap~:
floorf, abs~: fabsf, sqrt~: sqrtf, batch 11 exp~ mtof~ dbtopow~ dbtorms~: expf, ftom~ powtodb~ rmstodb~: logf,
cos~: floorf / fabsf / fmaf, batch 12 bp~: the coefficient chain's cosf / powf, batch 13 vcf~: cosf / sqrtf)
pass under the C1 libm bar if they differ only through libm (D-OP1); rows tagged
`szero` (batch 6 min / max of two zeros of different sign; batch 10 / 11 / 12 signal rows on +-0, whose sign the dac~
hides) have a libm-defined sign, predicted; rows tagged `ub` (batch 7 `&` `|` `<<` `>>`) are undefined in
hvcc's C, predicted as x86-64 gcc does them; rows tagged `nan` (batch 8; batch 10-13 NaN
signals) print or render a NaN (sign predicted in batch 8); rows tagged `poly` (batch 11 cos~) compute hvcc's OWN
cosine polynomial, which pdlang keeps (D-OP1 / B-OP4); rows tagged `fma` (batch 11 cos~ powtodb~ rmstodb~, batch
12 czero~ / czero_rev~ outlet 1, batch 13 vd~ / delread4~'s interpolation and the [*~] -> [+~] sources) contain
a *~ -> +~ pair hv2ir fuses into one fmaf (one rounding), on hvcc native AND hvcc emcc (hvcc's unfused emcc
branch keys on a legacy `EMSCRIPTEN` macro the pinned emcc does not define, measured); rows tagged `den` (batch
12 / 13) feed denormal samples (neither build flushes them); rows tagged `unstable` (batch 12) run a filter whose
pole is on or outside the unit circle. Batch 10's to 13's sig rows are ALSO checked against an expected signal
written from the quoted kernels, on hvcc native and hvcc emcc, before any pdlang run.

Gate: the passing sig rows of batches 1, 3, 4 and 10 to 19 (and of their follow-up lists) are the compliance suite's `hvfsig-` rows (`tests/cases/hvfsig.mk`, the probes copied to `tests/patches/hvfsig/`), vs hvcc's own C, with the `fma` check of the leg's fused multiply-add and fast-math bars. Every batch's passing ctl rows are the compliance suite's `hvfctl-` rows (`tests/cases/hvfctl.mk`, the probes copied to `tests/patches/hvfctl/`), vs hvcc's own C. The batches' passing MIDI rows (batch 17's host input, batch 18's host output, and MIDI beside a signal path) are the compliance suite's `hvfmidi-` rows (`tests/cases/hvfmidi.mk`), vs hvcc's own C.

Batch 14 (cycle 83) adds ctl rows for the signal-to-control bridges and the control tables (the trace vs a
golden written from the quotes), sig rows for dac~ (one constant per hvcc output buffer) and par rows for
adc~ (`param_vectors.py --probe-audio`: the shared input and an audio spot golden). Rows tagged `nan`
predict x86's negative default NaN (`-nan`) natively; rows tagged `szero` print a -0.

Batch 15 (cycle 84) adds ctl rows for the GUI value objects, `loadbang` and `until` (the trace vs a golden
written from the quotes, on hvcc native and hvcc emcc before any pdlang run).

Batch 16 (cycle 85) adds ctl rows for `list` (one table per subcommand, plus the subcommands hvcc rejects
or accepts beyond vanilla), `hradio` `vradio` `knob`, `bang~` (over several process() calls) and `cnv`.

Batch 17 (cycle 86) adds the MIDI input objects: `midi` rows are driven by HOST messages through
`harness/midi_vectors.py`'s event route (their passing rows are now the compliance suite's `hvfmidi-` rows,
`tests/cases/hvfmidi.mk`, the probes in `tests/patches/hvfmidi/`), `ctl` rows send to the MIDI receivers from inside the patch.

Batch 18 (cycle 87) adds the MIDI output objects: every row is an `out` probe run through
`harness/midi_vectors.py`'s midi_out route (`--out-probe`: the send hook of hvcc's test_midi_out.cpp); the
passing rows are now the compliance suite's `hvfmidi-` rows, each host send a line of the trace (`tests/cases/hvfmidi.mk`,
the probes in `tests/patches/hvfmidi/`).

Batch 19 (cycle 88) adds the cyclone comparison and bitwise signal objects: sig rows, each checked
against an expected signal written from the quoted kernels on hvcc native and hvcc emcc before any
pdlang run (as batch 10); the passing rows are the compliance suite's `hvfsig-f88_*` rows
(`tests/cases/hvfsig.mk`). Rows tagged `ub` convert a NaN, +-inf or an out-of-int-range float to int (undefined in
hvcc's C), predicted as x86-64 does it (INT_MIN); one whose hvcc native and emcc renders differ is
`not run` with the measured difference.

| batch | object | forms | lowered, MATCH | refused | MISMATCH | hvcc rejects | not run | Parser `full`? | table |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `osc~` | 17 | 13 | 3 | 0 | 1 | 0 | no | [harness/forms/osc.md](../harness/forms/osc.md) |
| 1 | `phasor~` | 17 | 13 | 3 | 0 | 1 | 0 | no | [harness/forms/phasor.md](../harness/forms/phasor.md) |
| 1 | `*~` | 20 | 17 | 0 | 0 | 3 | 0 | yes | [harness/forms/mul.md](../harness/forms/mul.md) |
| 1 | `+~` | 19 | 16 | 0 | 0 | 3 | 0 | yes | [harness/forms/add.md](../harness/forms/add.md) |
| 1 | `lop~` | 14 | 6 | 8 | 0 | 0 | 0 | no | [harness/forms/lop.md](../harness/forms/lop.md) |
| 1 | `line~` | 15 | 14 | 1 | 0 | 0 | 0 | no | [harness/forms/line.md](../harness/forms/line.md) |
| 1 | `delay` | 18 | 15 | 1 | 1 | 1 | 0 | no | [harness/forms/delay.md](../harness/forms/delay.md) |
| 1 | `metro` | 15 | 13 | 1 | 0 | 0 | 1 | no | [harness/forms/metro.md](../harness/forms/metro.md) |
| 1 | `float` | 15 | 9 | 6 | 0 | 0 | 0 | no | [harness/forms/float.md](../harness/forms/float.md) |
| 2 | `pack` | 21 | 18 | 1 | 0 | 2 | 0 | no | [harness/forms/pack.md](../harness/forms/pack.md) |
| 2 | `unpack` | 13 | 12 | 0 | 0 | 1 | 0 | yes | [harness/forms/unpack.md](../harness/forms/unpack.md) |
| 2 | `route` | 20 | 17 | 0 | 0 | 3 | 0 | yes | [harness/forms/route.md](../harness/forms/route.md) |
| 2 | `select` / `sel` | 19 | 16 | 0 | 0 | 3 | 0 | yes | [harness/forms/select.md](../harness/forms/select.md) |
| 2 | `trigger` / `t` | 19 | 12 | 4 | 0 | 3 | 0 | no | [harness/forms/trigger.md](../harness/forms/trigger.md) |
| 2 | `moses` | 16 | 14 | 2 | 0 | 0 | 0 | no | [harness/forms/moses.md](../harness/forms/moses.md) |
| 2 | `spigot` | 15 | 14 | 0 | 0 | 1 | 0 | yes | [harness/forms/spigot.md](../harness/forms/spigot.md) |
| 2 | `line` (control) | 21 | 21 | 0 | 0 | 0 | 0 | yes | [harness/forms/line_ctl.md](../harness/forms/line_ctl.md) |
| 3 | `int` / `i` | 18 | 14 | 3 | 0 | 1 | 0 | no | [harness/forms/int.md](../harness/forms/int.md) |
| 3 | `change` | 16 | 14 | 2 | 0 | 0 | 0 | no | [harness/forms/change.md](../harness/forms/change.md) |
| 3 | `swap` | 15 | 12 | 3 | 0 | 0 | 0 | no | [harness/forms/swap.md](../harness/forms/swap.md) |
| 3 | `clip` | 17 | 15 | 2 | 0 | 0 | 0 | no | [harness/forms/clip.md](../harness/forms/clip.md) |
| 3 | `pipe` | 24 | 20 | 2 | 0 | 2 | 0 | no | [harness/forms/pipe.md](../harness/forms/pipe.md) |
| 3 | `timer` | 16 | 15 | 1 | 0 | 0 | 0 | no | [harness/forms/timer.md](../harness/forms/timer.md) |
| 3 | `sig~` | 13 | 10 | 2 | 0 | 1 | 0 | no | [harness/forms/sig.md](../harness/forms/sig.md) |
| 3 | `hip~` | 15 | 7 | 8 | 0 | 0 | 0 | no | [harness/forms/hip.md](../harness/forms/hip.md) |
| 4 | `random` | 24 | 21 | 3 | 0 | 0 | 0 | no | [harness/forms/random.md](../harness/forms/random.md) |
| 4 | `send` / `s` + `receive` / `r` | 25 | 18 | 5 | 0 | 2 | 0 | no | [harness/forms/send_receive.md](../harness/forms/send_receive.md) |
| 4 | `symbol` | 16 | 5 | 11 | 0 | 0 | 0 | no | [harness/forms/symbol.md](../harness/forms/symbol.md) |
| 4 | `bang` / `b` | 11 | 11 | 0 | 0 | 0 | 0 | yes | [harness/forms/bang.md](../harness/forms/bang.md) |
| 4 | `print` | 15 | 14 | 0 | 0 | 1 | 0 | yes | [harness/forms/print.md](../harness/forms/print.md) |
| 4 | `mtof` | 16 | 15 | 1 | 0 | 0 | 0 | no | [harness/forms/mtof.md](../harness/forms/mtof.md) |
| 4 | `noise~` | 13 | 4 | 9 | 0 | 0 | 0 | no | [harness/forms/noise.md](../harness/forms/noise.md) |
| 5 | `+` (control) | 29 | 25 | 2 | 0 | 2 | 0 | no | [harness/forms/binop_add.md](../harness/forms/binop_add.md) |
| 5 | `-` (control) | 25 | 22 | 3 | 0 | 0 | 0 | no | [harness/forms/binop_sub.md](../harness/forms/binop_sub.md) |
| 5 | `*` (control) | 25 | 23 | 2 | 0 | 0 | 0 | no | [harness/forms/binop_mul.md](../harness/forms/binop_mul.md) |
| 5 | `/` (control) | 28 | 26 | 2 | 0 | 0 | 0 | no | [harness/forms/binop_div.md](../harness/forms/binop_div.md) |
| 5 | `div` (control) | 30 | 27 | 1 | 0 | 1 | 1 | no | [harness/forms/binop_intdiv.md](../harness/forms/binop_intdiv.md) |
| 5 | `mod` (control) | 31 | 28 | 2 | 0 | 1 | 0 | no | [harness/forms/binop_mod.md](../harness/forms/binop_mod.md) |
| 5 | `%` (control) | 27 | 25 | 2 | 0 | 0 | 0 | no | [harness/forms/binop_bimod.md](../harness/forms/binop_bimod.md) |
| 5 | `pow` (control) | 31 | 29 | 2 | 0 | 0 | 0 | no | [harness/forms/binop_pow.md](../harness/forms/binop_pow.md) |
| 6 | `>` (control) | 30 | 25 | 3 | 0 | 2 | 0 | no | [harness/forms/cmp_gt.md](../harness/forms/cmp_gt.md) |
| 6 | `<` (control) | 30 | 25 | 3 | 0 | 2 | 0 | no | [harness/forms/cmp_lt.md](../harness/forms/cmp_lt.md) |
| 6 | `>=` (control) | 30 | 25 | 3 | 0 | 2 | 0 | no | [harness/forms/cmp_gte.md](../harness/forms/cmp_gte.md) |
| 6 | `<=` (control) | 30 | 25 | 3 | 0 | 2 | 0 | no | [harness/forms/cmp_lte.md](../harness/forms/cmp_lte.md) |
| 6 | `==` (control) | 30 | 25 | 3 | 0 | 2 | 0 | no | [harness/forms/cmp_eq.md](../harness/forms/cmp_eq.md) |
| 6 | `!=` (control) | 30 | 25 | 3 | 0 | 2 | 0 | no | [harness/forms/cmp_neq.md](../harness/forms/cmp_neq.md) |
| 6 | `min` (control) | 30 | 23 | 3 | 0 | 2 | 2 | no | [harness/forms/cmp_min.md](../harness/forms/cmp_min.md) |
| 6 | `max` (control) | 30 | 23 | 3 | 0 | 2 | 2 | no | [harness/forms/cmp_max.md](../harness/forms/cmp_max.md) |
| 7 | `&` (control) | 32 | 26 | 2 | 0 | 2 | 2 | no | [harness/forms/bit_and.md](../harness/forms/bit_and.md) |
| 7 | `\|` (control) | 32 | 26 | 3 | 0 | 2 | 1 | no | [harness/forms/bit_or.md](../harness/forms/bit_or.md) |
| 7 | `&&` (control) | 31 | 26 | 3 | 0 | 2 | 0 | no | [harness/forms/logic_and.md](../harness/forms/logic_and.md) |
| 7 | `\|\|` (control) | 31 | 26 | 3 | 0 | 2 | 0 | no | [harness/forms/logic_or.md](../harness/forms/logic_or.md) |
| 7 | `<<` (control) | 34 | 26 | 6 | 0 | 2 | 0 | no | [harness/forms/shift_left.md](../harness/forms/shift_left.md) |
| 7 | `>>` (control) | 34 | 26 | 6 | 0 | 2 | 0 | no | [harness/forms/shift_right.md](../harness/forms/shift_right.md) |
| 7 | `atan2` (control) | 38 | 33 | 5 | 0 | 0 | 0 | no | [harness/forms/atan2.md](../harness/forms/atan2.md) |
| 8 | `abs` (control) | 25 | 19 | 5 | 0 | 1 | 0 | no | [harness/forms/unop_abs.md](../harness/forms/unop_abs.md) |
| 8 | `sqrt` (control) | 27 | 21 | 5 | 0 | 1 | 0 | no | [harness/forms/unop_sqrt.md](../harness/forms/unop_sqrt.md) |
| 8 | `exp` (control) | 31 | 25 | 5 | 0 | 1 | 0 | no | [harness/forms/unop_exp.md](../harness/forms/unop_exp.md) |
| 8 | `log` (control) | 27 | 21 | 5 | 0 | 1 | 0 | no | [harness/forms/unop_log.md](../harness/forms/unop_log.md) |
| 8 | `sin` (control) | 27 | 19 | 7 | 0 | 1 | 0 | no | [harness/forms/unop_sin.md](../harness/forms/unop_sin.md) |
| 8 | `cos` (control) | 26 | 18 | 7 | 0 | 1 | 0 | no | [harness/forms/unop_cos.md](../harness/forms/unop_cos.md) |
| 8 | `tan` (control) | 26 | 18 | 7 | 0 | 1 | 0 | no | [harness/forms/unop_tan.md](../harness/forms/unop_tan.md) |
| 8 | `atan` (control) | 26 | 20 | 5 | 0 | 1 | 0 | no | [harness/forms/unop_atan.md](../harness/forms/unop_atan.md) |
| 8 | `wrap` (control) | 29 | 21 | 7 | 0 | 1 | 0 | no | [harness/forms/unop_wrap.md](../harness/forms/unop_wrap.md) |
| 8 | other heavy.lang unop names | 15 | 0 | 0 | 0 | 15 | 0 | n/a | [harness/forms/unop_other.md](../harness/forms/unop_other.md) |
| 9 | `ftom` (control) | 29 | 23 | 5 | 0 | 1 | 0 | no | [harness/forms/ftom.md](../harness/forms/ftom.md) |
| 9 | `dbtopow` (control) | 30 | 24 | 5 | 0 | 1 | 0 | no | [harness/forms/dbtopow.md](../harness/forms/dbtopow.md) |
| 9 | `dbtorms` (control) | 29 | 23 | 5 | 0 | 1 | 0 | no | [harness/forms/dbtorms.md](../harness/forms/dbtorms.md) |
| 9 | `powtodb` (control) | 30 | 24 | 5 | 0 | 1 | 0 | no | [harness/forms/powtodb.md](../harness/forms/powtodb.md) |
| 9 | `rmstodb` (control) | 28 | 22 | 5 | 0 | 1 | 0 | no | [harness/forms/rmstodb.md](../harness/forms/rmstodb.md) |
| 9 | `makenote` (control) | 35 | 27 | 6 | 0 | 2 | 0 | no | [harness/forms/makenote.md](../harness/forms/makenote.md) |
| 9 | `stripnote` (control) | 23 | 19 | 3 | 0 | 1 | 0 | no | [harness/forms/stripnote.md](../harness/forms/stripnote.md) |
| 10 | `-~` (signal) | 32 | 21 | 6 | 0 | 5 | 0 | no | [harness/forms/sig_sub.md](../harness/forms/sig_sub.md) |
| 10 | `/~` (signal) | 38 | 26 | 7 | 0 | 5 | 0 | no | [harness/forms/sig_div.md](../harness/forms/sig_div.md) |
| 10 | `max~` (signal) | 35 | 23 | 7 | 0 | 5 | 0 | no | [harness/forms/sig_max.md](../harness/forms/sig_max.md) |
| 10 | `min~` (signal) | 35 | 23 | 7 | 0 | 5 | 0 | no | [harness/forms/sig_min.md](../harness/forms/sig_min.md) |
| 10 | `clip~` (signal) | 25 | 10 | 14 | 0 | 1 | 0 | no | [harness/forms/sig_clip.md](../harness/forms/sig_clip.md) |
| 10 | `wrap~` (signal) | 18 | 10 | 7 | 0 | 1 | 0 | no | [harness/forms/sig_wrap.md](../harness/forms/sig_wrap.md) |
| 10 | `abs~` (signal) | 18 | 10 | 7 | 0 | 1 | 0 | no | [harness/forms/sig_abs.md](../harness/forms/sig_abs.md) |
| 10 | `sqrt~` (signal) | 18 | 10 | 7 | 0 | 1 | 0 | no | [harness/forms/sig_sqrt.md](../harness/forms/sig_sqrt.md) |
| 11 | `exp~` (signal) | 20 | 12 | 7 | 0 | 1 | 0 | no | [harness/forms/sig_exp.md](../harness/forms/sig_exp.md) |
| 11 | `cos~` (signal) | 20 | 12 | 7 | 0 | 1 | 0 | no | [harness/forms/sig_cos.md](../harness/forms/sig_cos.md) |
| 11 | `mtof~` (signal) | 20 | 11 | 8 | 0 | 1 | 0 | no | [harness/forms/sig_mtof.md](../harness/forms/sig_mtof.md) |
| 11 | `ftom~` (signal) | 20 | 11 | 8 | 0 | 1 | 0 | no | [harness/forms/sig_ftom.md](../harness/forms/sig_ftom.md) |
| 11 | `dbtopow~` (signal) | 22 | 13 | 8 | 0 | 1 | 0 | no | [harness/forms/sig_dbtopow.md](../harness/forms/sig_dbtopow.md) |
| 11 | `dbtorms~` (signal) | 22 | 13 | 8 | 0 | 1 | 0 | no | [harness/forms/sig_dbtorms.md](../harness/forms/sig_dbtorms.md) |
| 11 | `powtodb~` (signal) | 21 | 12 | 8 | 0 | 1 | 0 | no | [harness/forms/sig_powtodb.md](../harness/forms/sig_powtodb.md) |
| 11 | `rmstodb~` (signal) | 21 | 12 | 8 | 0 | 1 | 0 | no | [harness/forms/sig_rmstodb.md](../harness/forms/sig_rmstodb.md) |
| 12 | `bp~` (signal) | 26 | 18 | 6 | 1 | 1 | 0 | no | [harness/forms/sig_bp.md](../harness/forms/sig_bp.md) |
| 12 | `biquad~` (signal) | 20 | 13 | 6 | 0 | 1 | 0 | no | [harness/forms/sig_biquad.md](../harness/forms/sig_biquad.md) |
| 12 | `rpole~` (signal) | 20 | 17 | 2 | 0 | 1 | 0 | no | [harness/forms/sig_rpole.md](../harness/forms/sig_rpole.md) |
| 12 | `rzero~` (signal) | 17 | 14 | 2 | 0 | 1 | 0 | no | [harness/forms/sig_rzero.md](../harness/forms/sig_rzero.md) |
| 12 | `rzero_rev~` (signal) | 17 | 14 | 2 | 0 | 1 | 0 | no | [harness/forms/sig_rzero_rev.md](../harness/forms/sig_rzero_rev.md) |
| 12 | `cpole~` (signal) | 20 | 15 | 4 | 0 | 1 | 0 | no | [harness/forms/sig_cpole.md](../harness/forms/sig_cpole.md) |
| 12 | `czero~` (signal) | 18 | 11 | 6 | 0 | 1 | 0 | no | [harness/forms/sig_czero.md](../harness/forms/sig_czero.md) |
| 12 | `czero_rev~` (signal) | 18 | 11 | 6 | 0 | 1 | 0 | no | [harness/forms/sig_czero_rev.md](../harness/forms/sig_czero_rev.md) |
| 13 | `delwrite~` (signal) | 20 | 9 | 5 | 0 | 6 | 0 | no | [harness/forms/sig_delwrite.md](../harness/forms/sig_delwrite.md) |
| 13 | `delread~` (signal) | 22 | 6 | 12 | 0 | 4 | 0 | no | [harness/forms/sig_delread.md](../harness/forms/sig_delread.md) |
| 13 | `vd~` (signal) | 18 | 14 | 2 | 0 | 2 | 0 | no | [harness/forms/sig_vd.md](../harness/forms/sig_vd.md) |
| 13 | `delread4~` (signal) | 15 | 11 | 2 | 0 | 2 | 0 | no | [harness/forms/sig_delread4.md](../harness/forms/sig_delread4.md) |
| 13 | `s~ / r~` (signal) | 18 | 9 | 6 | 0 | 3 | 0 | no | [harness/forms/sig_sndrcv.md](../harness/forms/sig_sndrcv.md) |
| 13 | `throw~ / catch~` (signal) | 18 | 11 | 4 | 0 | 3 | 0 | no | [harness/forms/sig_thrwctch.md](../harness/forms/sig_thrwctch.md) |
| 13 | `samphold~` (signal) | 16 | 8 | 7 | 0 | 1 | 0 | no | [harness/forms/sig_samphold.md](../harness/forms/sig_samphold.md) |
| 13 | `vcf~` (signal) | 24 | 20 | 3 | 0 | 1 | 0 | no | [harness/forms/sig_vcf.md](../harness/forms/sig_vcf.md) |
| 14 | `snapshot~` (control) | 20 | 15 | 3 | 1 | 1 | 0 | no | [harness/forms/sig_snapshot.md](../harness/forms/sig_snapshot.md) |
| 14 | `env~` (control) | 23 | 19 | 2 | 0 | 2 | 0 | no | [harness/forms/sig_env.md](../harness/forms/sig_env.md) |
| 14 | `threshold~` (control) | 26 | 21 | 2 | 1 | 2 | 0 | no | [harness/forms/sig_threshold.md](../harness/forms/sig_threshold.md) |
| 14 | `adc~` (audio input) | 16 | 11 | 0 | 0 | 5 | 0 | yes | [harness/forms/sig_adc.md](../harness/forms/sig_adc.md) |
| 14 | `dac~` (signal) | 19 | 7 | 4 | 2 | 6 | 0 | no | [harness/forms/sig_dac.md](../harness/forms/sig_dac.md) |
| 14 | `tabread` (control) | 25 | 19 | 3 | 0 | 3 | 0 | no | [harness/forms/tabread.md](../harness/forms/tabread.md) |
| 14 | `tabwrite` (control) | 24 | 18 | 3 | 0 | 3 | 0 | no | [harness/forms/tabwrite.md](../harness/forms/tabwrite.md) |
| 14 | `table` (control) | 19 | 4 | 12 | 0 | 2 | 1 | no | [harness/forms/table.md](../harness/forms/table.md) |
| 15 | `tgl` (control) | 22 | 12 | 7 | 0 | 3 | 0 | no | [harness/forms/tgl.md](../harness/forms/tgl.md) |
| 15 | `bng` (control) | 14 | 12 | 1 | 0 | 1 | 0 | no | [harness/forms/bng.md](../harness/forms/bng.md) |
| 15 | `floatatom` (control) | 15 | 11 | 3 | 0 | 1 | 0 | no | [harness/forms/floatatom.md](../harness/forms/floatatom.md) |
| 15 | `symbolatom` (control) | 8 | 8 | 0 | 0 | 0 | 0 | yes | [harness/forms/symbolatom.md](../harness/forms/symbolatom.md) |
| 15 | `nbx` (control) | 16 | 11 | 4 | 0 | 1 | 0 | no | [harness/forms/nbx.md](../harness/forms/nbx.md) |
| 15 | `hsl` (control) | 16 | 11 | 4 | 0 | 1 | 0 | no | [harness/forms/hsl.md](../harness/forms/hsl.md) |
| 15 | `vsl` (control) | 16 | 11 | 4 | 0 | 1 | 0 | no | [harness/forms/vsl.md](../harness/forms/vsl.md) |
| 15 | `loadbang` (control) | 17 | 16 | 0 | 0 | 1 | 0 | yes | [harness/forms/loadbang_obj.md](../harness/forms/loadbang_obj.md) |
| 15 | `until` (control) | 17 | 16 | 0 | 0 | 0 | 1 | no | [harness/forms/until.md](../harness/forms/until.md) |
| 16 | `list append` (control) | 22 | 21 | 1 | 0 | 0 | 0 | no | [harness/forms/list_append.md](../harness/forms/list_append.md) |
| 16 | `list prepend` (control) | 12 | 11 | 1 | 0 | 0 | 0 | no | [harness/forms/list_prepend.md](../harness/forms/list_prepend.md) |
| 16 | `list split` (control) | 20 | 18 | 1 | 0 | 0 | 1 | no | [harness/forms/list_split.md](../harness/forms/list_split.md) |
| 16 | `list trim` (control) | 12 | 11 | 1 | 0 | 0 | 0 | no | [harness/forms/list_trim.md](../harness/forms/list_trim.md) |
| 16 | `list length` (control) | 11 | 11 | 0 | 0 | 0 | 0 | yes | [harness/forms/list_length.md](../harness/forms/list_length.md) |
| 16 | `list store` (control) | 46 | 42 | 1 | 0 | 2 | 1 | no | [harness/forms/list_store.md](../harness/forms/list_store.md) |
| 16 | `list (other)` (control) | 10 | 0 | 2 | 0 | 8 | 0 | no | [harness/forms/list_other.md](../harness/forms/list_other.md) |
| 16 | `hradio` (control) | 18 | 13 | 3 | 0 | 2 | 0 | no | [harness/forms/hradio.md](../harness/forms/hradio.md) |
| 16 | `vradio` (control) | 18 | 13 | 3 | 0 | 2 | 0 | no | [harness/forms/vradio.md](../harness/forms/vradio.md) |
| 16 | `knob` (control) | 20 | 13 | 5 | 0 | 2 | 0 | no | [harness/forms/knob.md](../harness/forms/knob.md) |
| 16 | `bang~` (control) | 9 | 0 | 9 | 0 | 0 | 0 | no | [harness/forms/sig_bang.md](../harness/forms/sig_bang.md) |
| 16 | `cnv` (control) | 10 | 8 | 0 | 0 | 2 | 0 | yes | [harness/forms/cnv.md](../harness/forms/cnv.md) |
| 17 | `notein` (MIDI input) | 31 | 26 | 2 | 1 | 2 | 0 | no | [harness/forms/midi_notein.md](../harness/forms/midi_notein.md) |
| 17 | `ctlin` (MIDI input) | 36 | 30 | 2 | 1 | 3 | 0 | no | [harness/forms/midi_ctlin.md](../harness/forms/midi_ctlin.md) |
| 17 | `bendin` (MIDI input) | 31 | 26 | 2 | 1 | 2 | 0 | no | [harness/forms/midi_bendin.md](../harness/forms/midi_bendin.md) |
| 17 | `pgmin` (MIDI input) | 31 | 26 | 2 | 1 | 2 | 0 | no | [harness/forms/midi_pgmin.md](../harness/forms/midi_pgmin.md) |
| 17 | `touchin` (MIDI input) | 31 | 26 | 2 | 1 | 2 | 0 | no | [harness/forms/midi_touchin.md](../harness/forms/midi_touchin.md) |
| 17 | `polytouchin` (MIDI input) | 31 | 26 | 2 | 1 | 2 | 0 | no | [harness/forms/midi_polytouchin.md](../harness/forms/midi_polytouchin.md) |
| 17 | `midiin` (MIDI input) | 21 | 16 | 3 | 1 | 1 | 0 | no | [harness/forms/midi_midiin.md](../harness/forms/midi_midiin.md) |
| 17 | `midirealtimein` (MIDI input) | 22 | 17 | 3 | 1 | 1 | 0 | no | [harness/forms/midi_midirealtimein.md](../harness/forms/midi_midirealtimein.md) |
| 18 | `noteout` (MIDI output) | 35 | 27 | 6 | 0 | 2 | 0 | no | [harness/forms/midi_noteout.md](../harness/forms/midi_noteout.md) |
| 18 | `ctlout` (MIDI output) | 36 | 27 | 7 | 0 | 2 | 0 | no | [harness/forms/midi_ctlout.md](../harness/forms/midi_ctlout.md) |
| 18 | `bendout` (MIDI output) | 31 | 23 | 7 | 0 | 1 | 0 | no | [harness/forms/midi_bendout.md](../harness/forms/midi_bendout.md) |
| 18 | `pgmout` (MIDI output) | 31 | 23 | 7 | 0 | 1 | 0 | no | [harness/forms/midi_pgmout.md](../harness/forms/midi_pgmout.md) |
| 18 | `touchout` (MIDI output) | 31 | 24 | 6 | 0 | 1 | 0 | no | [harness/forms/midi_touchout.md](../harness/forms/midi_touchout.md) |
| 18 | `polytouchout` (MIDI output) | 35 | 27 | 6 | 0 | 2 | 0 | no | [harness/forms/midi_polytouchout.md](../harness/forms/midi_polytouchout.md) |
| 18 | `midiout` (MIDI output) | 25 | 22 | 2 | 0 | 0 | 1 | no | [harness/forms/midi_midiout.md](../harness/forms/midi_midiout.md) |
| 19 | `lessthan~` (cyclone signal) | 41 | 36 | 0 | 0 | 5 | 0 | yes | [harness/forms/sig_lessthan.md](../harness/forms/sig_lessthan.md) |
| 19 | `greaterthan~` (cyclone signal) | 41 | 36 | 0 | 0 | 5 | 0 | yes | [harness/forms/sig_greaterthan.md](../harness/forms/sig_greaterthan.md) |
| 19 | `lessthaneq~` (cyclone signal) | 41 | 36 | 0 | 0 | 5 | 0 | yes | [harness/forms/sig_lessthaneq.md](../harness/forms/sig_lessthaneq.md) |
| 19 | `greaterthaneq~` (cyclone signal) | 41 | 36 | 0 | 0 | 5 | 0 | yes | [harness/forms/sig_greaterthaneq.md](../harness/forms/sig_greaterthaneq.md) |
| 19 | `equals~` (cyclone signal) | 41 | 36 | 0 | 0 | 5 | 0 | yes | [harness/forms/sig_equals.md](../harness/forms/sig_equals.md) |
| 19 | `notequals~` (cyclone signal) | 41 | 36 | 0 | 0 | 5 | 0 | yes | [harness/forms/sig_notequals.md](../harness/forms/sig_notequals.md) |
| 19 | `bitand~` (cyclone signal) | 32 | 28 | 0 | 0 | 1 | 3 | yes | [harness/forms/sig_bitand.md](../harness/forms/sig_bitand.md) |
| 19 | `bitor~` (cyclone signal) | 32 | 27 | 0 | 0 | 1 | 4 | yes | [harness/forms/sig_bitor.md](../harness/forms/sig_bitor.md) |
| 19 | `bitxor~` (cyclone signal) | 32 | 27 | 0 | 0 | 1 | 4 | yes | [harness/forms/sig_bitxor.md](../harness/forms/sig_bitxor.md) |
| 19 | `bitnot~` (cyclone signal) | 24 | 19 | 0 | 0 | 1 | 4 | yes | [harness/forms/sig_bitnot.md](../harness/forms/sig_bitnot.md) |

Total forms: 3746 (batch 1: 150, batch 2: 144, batch 3: 134, batch 4: 120, batch 5: 226, batch 6: 240, batch 7: 232, batch 8: 259, batch 9: 204, batch 10: 219, batch 11: 166, batch 12: 156, batch 13: 151, batch 14: 172, batch 15: 141, batch 16: 208, batch 17: 234, batch 18: 224, batch 19: 366).

<!-- vanilla-0.56-5 begin: generated by harness/forms/vanilla.py --render; do not edit -->

## Vanilla Pd 0.56-5 objects

Generated by `python3 harness/forms/vanilla.py --render` from `harness/forms/vanilla-0.56-5.tsv`, which `vanilla.py --build` measured (cycle 144, GOALS D5 step 1; evidence `35ea9b65:harness/evidence/vanilla-cycle144/RESULTS.md`). The compliance test suite holds each probe's result per mode as a row (`tests/cases/vanilla.mk`, written by `vanilla.py --rows`; `tests/README.md` "Vanilla Pd's boxes"), and `quick` fails when this section is not the tsv's (`vanilla.py --render-check`).

Vanilla Pd is the authority: `harness/forms/pd_classes.c`, linked against the image's libpd 0.16.1 (Pd 0.56-5, pure-data f009fd8d), lists every creator of `pd_objectmaker` and creates each box with no arguments in an empty canvas, one process per box; its inlets / outlets (s = signal, c = control) are what Pd reports. The subcommand forms of `list`, `text`, `array`, `scalar` and `file` are rows of their own. A name a scan of Pd's source finds but Pd does not create is listed under "Not created". `hvcc` = hvcc's pd2hv parses the box name (for a subcommand row, its first word). Per mode, pdlang compiles one probe per row (`-fcompat=<mode> -c`; every inlet fed, every outlet observed): `lowered`, `refused` (its first error), `unknown` (pdlang's unknown-class error) or `error` (a crash or a timeout).

The args probe (cycle 145, D5 step 2a; evidence `35ea9b65:harness/evidence/vanilla-cycle145/RESULTS.md`) compiles the box again with typical constant creation arguments (`args box`): every signal inlet fed by `[sig~ 1]`, no control inlet connected except a `[loadbang]` bang into the left inlet of a control box (no signal port, a name without `~`), every outlet observed, with the partner the box needs (`[delwrite~ p145d 100]` / `[delread~ p145d 10]`, `[s~ p145s]`, `[throw~ p145c]` / `[catch~ p145c]`, `[table p145t 64]`, `[text define p145x]`) and, for `inlet` / `inlet~` / `outlet` / `outlet~` / `pd`, a subpatch `[pd p145w]` around them. A mode that does not lower it compiles it again with an idle `[r pin] -> [print p145q]` (the run-time queue route; `lowered` there counts as lowered). `class gap` = libpd mode lowers the row under neither probe: the class itself is not lowered, or both probes hit a probe limit (RESULTS.md names those).

Objects Pd creates: 317 rows (32 aliases, 53 subcommand forms, 11 `extra/` objects; 86 signal, 180 control, 19 GUI, 21 structure). Names found by the source scan that Pd does not create: 13.

| probe | mode | lowered | refused | unknown | error |
|---|---|---|---|---|---|
| fed inlets | hvcc | 141 | 176 | 0 | 0 |
| fed inlets | libpd | 182 | 135 | 0 | 0 |
| fed inlets | pdlang | 182 | 135 | 0 | 0 |
| args | hvcc | 172 | 145 | 0 | 0 |
| args | libpd | 237 | 80 | 0 | 0 |
| args | pdlang | 237 | 80 | 0 | 0 |

Class gaps (libpd mode lowers neither probe): 78 of 317 created rows.

| object | alias of | kind | in | out | hvcc | FORMS batch | Parser `full`? | hvcc mode | libpd mode | pdlang mode | args box | args hvcc | args libpd | args pdlang | class gap |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `pd` |  | control | - | - | yes |  |  | refused | refused | refused | `pd p145w [inlet~ -> *~ 1 -> outlet~]` | lowered | lowered | lowered | no |
| `page` | pd | control | - | - | no |  |  | refused | refused | refused | `page p145w [inlet~ -> *~ 1 -> outlet~]` | refused | lowered | lowered | no |
| `declare` |  | control | - | - | yes |  |  | lowered | lowered | lowered | `declare` | lowered | lowered | lowered | no |
| `savestate` |  | control | c | cc | no |  |  | refused | refused | refused | `savestate` | refused | refused | refused | yes |
| `bng` |  | GUI | c | c | yes | 15 | no | lowered | lowered | lowered | `bng 19 250 50 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000` | lowered | lowered | lowered | no |
| `cnv` |  | GUI | - | - | yes | 16 | yes | lowered | lowered | lowered | `cnv` | lowered | lowered | lowered | no |
| `my_canvas` | cnv | GUI | - | - | no | 16 | yes | refused | lowered | lowered | `my_canvas` | refused | lowered | lowered | no |
| `nbx` |  | GUI | c | c | yes | 15 | no | refused | lowered | lowered | `nbx 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256` | lowered | lowered | lowered | no |
| `my_numbox` | nbx | GUI | c | c | no | 15 | no | refused | lowered | lowered | `my_numbox 5 14 -1e+37 1e+37 0 0 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0 256` | refused | lowered | lowered | no |
| `hradio` |  | GUI | c | c | yes | 16 | no | refused | lowered | lowered | `hradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0` | lowered | lowered | lowered | no |
| `vradio` |  | GUI | c | c | yes | 16 | no | refused | lowered | lowered | `vradio 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0` | lowered | lowered | lowered | no |
| `rdb` | hradio | GUI | c | c | no | 16 | no | refused | lowered | lowered | `rdb 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0` | refused | lowered | lowered | no |
| `radiobut` | hradio | GUI | c | c | no | 16 | no | refused | lowered | lowered | `radiobut 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0` | refused | lowered | lowered | no |
| `radiobutton` | hradio | GUI | c | c | no | 16 | no | refused | lowered | lowered | `radiobutton 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0` | refused | lowered | lowered | no |
| `hdl` |  | GUI | c | c | no |  |  | refused | lowered | lowered | `hdl 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0` | refused | lowered | lowered | no |
| `vdl` |  | GUI | c | c | no |  |  | refused | lowered | lowered | `vdl 15 1 0 8 empty empty empty 0 -8 0 10 #fcfcfc #000000 #000000 0` | refused | lowered | lowered | no |
| `hsl` |  | GUI | c | c | yes | 15 | no | refused | lowered | lowered | `hsl 128 15 0 1 0 0 empty empty empty -2 -8 0 10 #c4c4fc #000000 #000000 0 1` | lowered | lowered | lowered | no |
| `vsl` |  | GUI | c | c | yes | 15 | no | refused | lowered | lowered | `vsl 15 128 0 1 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1` | lowered | lowered | lowered | no |
| `hslider` | hsl | GUI | c | c | no | 15 | no | refused | lowered | lowered | `hslider 128 15 0 1 0 0 empty empty empty -2 -8 0 10 #c4c4fc #000000 #000000 0 1` | refused | lowered | lowered | no |
| `vslider` |  | GUI | c | c | no |  |  | refused | lowered | lowered | `vslider 15 128 0 1 0 0 empty empty empty 0 -9 0 10 #fcfcfc #000000 #000000 0 1` | refused | lowered | lowered | no |
| `tgl` |  | GUI | c | c | yes | 15 | no | refused | lowered | lowered | `tgl 19 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000 0 1` | lowered | lowered | lowered | no |
| `toggle` | tgl | GUI | c | c | no | 15 | no | refused | lowered | lowered | `toggle 19 0 empty empty empty 0 -10 0 12 #fcfcfc #000000 #000000 0 1` | refused | lowered | lowered | no |
| `vu` |  | GUI | cc | cc | no |  |  | refused | lowered | lowered | `vu` | refused | lowered | lowered | no |
| `inlet` |  | control | - | c | yes |  |  | refused | refused | refused | `pd p145w [inlet -> outlet]` | lowered | lowered | lowered | no |
| `inlet~` |  | signal | c | sc | yes |  |  | refused | refused | refused | `pd p145w [inlet~ -> *~ 1 -> outlet~]` | lowered | lowered | lowered | no |
| `outlet` |  | control | c | - | yes |  |  | refused | refused | refused | `pd p145w [inlet -> outlet]` | lowered | lowered | lowered | no |
| `outlet~` |  | signal | s | - | yes |  |  | refused | refused | refused | `pd p145w [inlet~ -> *~ 1 -> outlet~]` | lowered | lowered | lowered | no |
| `struct` |  | structure | c | c | no |  |  | refused | refused | refused | `struct` | refused | refused | refused | yes |
| `template` |  | structure | c | c | no |  |  | refused | refused | refused | `template` | refused | refused | refused | yes |
| `drawpolygon` |  | structure | c | - | no |  |  | refused | refused | refused | `drawpolygon` | refused | refused | refused | yes |
| `drawcurve` |  | structure | c | - | no |  |  | refused | refused | refused | `drawcurve` | refused | refused | refused | yes |
| `filledpolygon` |  | structure | c | - | no |  |  | refused | refused | refused | `filledpolygon` | refused | refused | refused | yes |
| `filledcurve` |  | structure | c | - | no |  |  | refused | refused | refused | `filledcurve` | refused | refused | refused | yes |
| `plot` |  | structure | c | - | no |  |  | refused | refused | refused | `plot` | refused | refused | refused | yes |
| `drawtext` |  | structure | c | - | no |  |  | refused | refused | refused | `drawtext` | refused | refused | refused | yes |
| `drawsymbol` | drawtext | structure | c | - | no |  |  | refused | refused | refused | `drawsymbol` | refused | refused | refused | yes |
| `drawnumber` | drawtext | structure | c | - | no |  |  | refused | refused | refused | `drawnumber` | refused | refused | refused | yes |
| `pointer` |  | structure | cc | cc | no |  |  | refused | refused | refused | `pointer` | refused | refused | refused | yes |
| `vpointer` | pointer | structure | cc | cc | no |  |  | refused | refused | refused | `vpointer` | refused | refused | refused | yes |
| `get` |  | structure | c | c | no |  |  | refused | refused | refused | `get` | refused | refused | refused | yes |
| `set` |  | structure | cc | - | no |  |  | refused | refused | refused | `set` | refused | refused | refused | yes |
| `element` |  | structure | cc | c | no |  |  | refused | refused | refused | `element` | refused | refused | refused | yes |
| `getsize` |  | structure | c | c | no |  |  | refused | refused | refused | `getsize` | refused | refused | refused | yes |
| `setsize` |  | structure | cc | - | no |  |  | refused | refused | refused | `setsize` | refused | refused | refused | yes |
| `append` |  | structure | cc | c | no |  |  | refused | refused | refused | `append` | refused | refused | refused | yes |
| `clone` |  | control | - | - | no |  |  | refused | refused | refused | `clone` | refused | refused | refused | yes |
| `mtof` |  | control | c | c | yes | 4 | no | lowered | lowered | lowered | `mtof` | lowered | lowered | lowered | no |
| `ftom` |  | control | c | c | yes | 9 | no | lowered | lowered | lowered | `ftom` | lowered | lowered | lowered | no |
| `powtodb` |  | control | c | c | yes | 9 | no | lowered | lowered | lowered | `powtodb` | lowered | lowered | lowered | no |
| `rmstodb` |  | control | c | c | yes | 9 | no | lowered | lowered | lowered | `rmstodb` | lowered | lowered | lowered | no |
| `dbtopow` |  | control | c | c | yes | 9 | no | lowered | lowered | lowered | `dbtopow` | lowered | lowered | lowered | no |
| `dbtorms` |  | control | c | c | yes | 9 | no | lowered | lowered | lowered | `dbtorms` | lowered | lowered | lowered | no |
| `print` |  | control | c | - | yes | 4 | yes | lowered | lowered | lowered | `print p145p` | lowered | lowered | lowered | no |
| `trace` |  | control | cc | c | no |  |  | refused | lowered | lowered | `trace` | refused | lowered | lowered | no |
| `int` |  | control | cc | c | yes | 3 | no | lowered | lowered | lowered | `int 0` | lowered | lowered | lowered | no |
| `i` | int | control | cc | c | yes | 3 | no | lowered | lowered | lowered | `i 0` | lowered | lowered | lowered | no |
| `f` | float | control | cc | c | yes | 1 | no | lowered | lowered | lowered | `f 0` | lowered | lowered | lowered | no |
| `b` | bang | control | c | c | yes | 4 | yes | lowered | lowered | lowered | `b` | lowered | lowered | lowered | no |
| `send` |  | control | cc | - | yes | 4 | no | lowered | lowered | lowered | `send p145r` | lowered | lowered | lowered | no |
| `s` | send | control | cc | - | yes | 4 | no | lowered | lowered | lowered | `s p145r` | lowered | lowered | lowered | no |
| `receive` |  | control | - | c | yes | 4 | no | lowered | lowered | lowered | `receive p145r` | lowered | lowered | lowered | no |
| `r` | receive | control | - | c | yes | 4 | no | lowered | lowered | lowered | `r p145r` | lowered | lowered | lowered | no |
| `select` |  | control | cc | cc | yes | 2 | yes | lowered | lowered | lowered | `select 1` | lowered | lowered | lowered | no |
| `sel` | select | control | cc | cc | yes | 2 | yes | lowered | lowered | lowered | `sel 1` | lowered | lowered | lowered | no |
| `route` |  | control | cc | cc | yes | 2 | yes | lowered | lowered | lowered | `route 1` | lowered | lowered | lowered | no |
| `pack` |  | control | cc | c | yes | 2 | no | lowered | lowered | lowered | `pack f f` | lowered | lowered | lowered | no |
| `unpack` |  | control | c | cc | yes | 2 | yes | lowered | lowered | lowered | `unpack f f` | lowered | lowered | lowered | no |
| `trigger` |  | control | c | cc | yes | 2 | no | lowered | lowered | lowered | `trigger b f` | lowered | lowered | lowered | no |
| `t` | trigger | control | c | cc | yes | 2 | no | lowered | lowered | lowered | `t b f` | lowered | lowered | lowered | no |
| `spigot` |  | control | cc | c | yes | 2 | yes | lowered | lowered | lowered | `spigot 1` | lowered | lowered | lowered | no |
| `moses` |  | control | cc | cc | yes | 2 | no | lowered | lowered | lowered | `moses 0.5` | lowered | lowered | lowered | no |
| `until` |  | control | cc | c | yes | 15 | no | lowered | lowered | lowered | `until` | lowered | refused | refused | no |
| `makefilename` |  | control | c | c | no |  |  | refused | refused | refused | `makefilename p145%d` | refused | lowered | lowered | no |
| `swap` |  | control | cc | cc | yes | 3 | no | lowered | lowered | lowered | `swap 1` | lowered | lowered | lowered | no |
| `fswap` | swap | control | cc | cc | no | 3 | no | refused | lowered | lowered | `fswap 1` | refused | lowered | lowered | no |
| `change` |  | control | c | c | yes | 3 | no | lowered | lowered | lowered | `change 0` | lowered | lowered | lowered | no |
| `value` |  | control | cc | c | no |  |  | refused | refused | refused | `value p145v` | refused | lowered | lowered | no |
| `v` | value | control | cc | c | no |  |  | refused | refused | refused | `v p145v` | refused | lowered | lowered | no |
| `delay` |  | control | cc | c | yes | 1 | no | lowered | lowered | lowered | `delay 100` | lowered | lowered | lowered | no |
| `del` | delay | control | cc | c | yes | 1 | no | lowered | lowered | lowered | `del 100` | lowered | lowered | lowered | no |
| `metro` |  | control | cc | c | yes | 1 | no | lowered | lowered | lowered | `metro 100` | lowered | lowered | lowered | no |
| `line` |  | control | ccc | c | yes | 2 | yes | lowered | lowered | lowered | `line 0 10` | lowered | lowered | lowered | no |
| `timer` |  | control | cc | c | yes | 3 | no | lowered | lowered | lowered | `timer` | lowered | lowered | lowered | no |
| `pipe` |  | control | cc | c | yes | 3 | no | lowered | lowered | lowered | `pipe 100` | lowered | lowered | lowered | no |
| `+` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `+ 1` | lowered | lowered | lowered | no |
| `-` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `- 1` | lowered | lowered | lowered | no |
| `*` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `* 1` | lowered | lowered | lowered | no |
| `/` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `/ 1` | lowered | lowered | lowered | no |
| `pow` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `pow 1` | lowered | lowered | lowered | no |
| `max` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `max 1` | lowered | lowered | lowered | no |
| `min` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `min 1` | lowered | lowered | lowered | no |
| `log` |  | control | cc | c | yes | 8 | no | lowered | lowered | lowered | `log 1` | lowered | lowered | lowered | no |
| `==` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `== 1` | lowered | lowered | lowered | no |
| `!=` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `!= 1` | lowered | lowered | lowered | no |
| `>` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `> 1` | lowered | lowered | lowered | no |
| `<` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `< 1` | lowered | lowered | lowered | no |
| `>=` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `>= 1` | lowered | lowered | lowered | no |
| `<=` |  | control | cc | c | yes | 6 | no | lowered | lowered | lowered | `<= 1` | lowered | lowered | lowered | no |
| `&` |  | control | cc | c | yes | 7 | no | lowered | lowered | lowered | `& 1` | lowered | lowered | lowered | no |
| `&&` |  | control | cc | c | yes | 7 | no | lowered | lowered | lowered | `&& 1` | lowered | lowered | lowered | no |
| `\|` |  | control | cc | c | yes |  |  | lowered | lowered | lowered | `\| 1` | lowered | lowered | lowered | no |
| `\|\|` |  | control | cc | c | yes |  |  | lowered | lowered | lowered | `\|\| 1` | lowered | lowered | lowered | no |
| `<<` |  | control | cc | c | yes | 7 | no | lowered | lowered | lowered | `<< 1` | lowered | lowered | lowered | no |
| `>>` |  | control | cc | c | yes | 7 | no | lowered | lowered | lowered | `>> 1` | lowered | lowered | lowered | no |
| `%` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `% 1` | lowered | lowered | lowered | no |
| `mod` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `mod 1` | lowered | lowered | lowered | no |
| `div` |  | control | cc | c | yes | 5 | no | lowered | lowered | lowered | `div 1` | lowered | lowered | lowered | no |
| `sin` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `sin` | lowered | lowered | lowered | no |
| `cos` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `cos` | lowered | lowered | lowered | no |
| `tan` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `tan` | lowered | lowered | lowered | no |
| `atan` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `atan` | lowered | lowered | lowered | no |
| `atan2` |  | control | cc | c | yes | 7 | no | lowered | lowered | lowered | `atan2 1` | lowered | lowered | lowered | no |
| `sqrt` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `sqrt` | lowered | lowered | lowered | no |
| `exp` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `exp` | lowered | lowered | lowered | no |
| `abs` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `abs` | lowered | lowered | lowered | no |
| `wrap` |  | control | c | c | yes | 8 | no | lowered | lowered | lowered | `wrap` | lowered | lowered | lowered | no |
| `clip` |  | control | ccc | c | yes | 3 | no | lowered | lowered | lowered | `clip 0 1` | lowered | lowered | lowered | no |
| `array` |  | control | c | c | no |  |  | refused | refused | refused | `array` | refused | refused | refused | yes |
| `table` |  | control | - | - | yes | 14 | no | refused | refused | refused | `table p145t 64` | lowered | lowered | lowered | no |
| `midiin` |  | control | - | cc | yes | 17 | no | lowered | lowered | lowered | `midiin` | lowered | lowered | lowered | no |
| `sysexin` |  | control | - | cc | no |  |  | refused | refused | refused | `sysexin` | refused | refused | refused | yes |
| `midirealtimein` |  | control | - | cc | yes | 17 | no | lowered | lowered | lowered | `midirealtimein` | lowered | lowered | lowered | no |
| `notein` |  | control | - | ccc | yes | 17 | no | lowered | lowered | lowered | `notein` | lowered | lowered | lowered | no |
| `ctlin` |  | control | - | ccc | yes | 17 | no | lowered | lowered | lowered | `ctlin` | lowered | lowered | lowered | no |
| `pgmin` |  | control | - | cc | yes | 17 | no | lowered | lowered | lowered | `pgmin` | lowered | lowered | lowered | no |
| `bendin` |  | control | - | cc | yes | 17 | no | lowered | lowered | lowered | `bendin` | lowered | lowered | lowered | no |
| `touchin` |  | control | - | cc | yes | 17 | no | lowered | lowered | lowered | `touchin` | lowered | lowered | lowered | no |
| `polytouchin` |  | control | - | ccc | yes | 17 | no | lowered | lowered | lowered | `polytouchin` | lowered | lowered | lowered | no |
| `midiout` |  | control | cc | - | yes | 18 | no | lowered | lowered | lowered | `midiout` | lowered | lowered | lowered | no |
| `noteout` |  | control | ccc | - | yes | 18 | no | lowered | lowered | lowered | `noteout` | lowered | lowered | lowered | no |
| `ctlout` |  | control | ccc | - | yes | 18 | no | lowered | lowered | lowered | `ctlout` | lowered | lowered | lowered | no |
| `pgmout` |  | control | cc | - | yes | 18 | no | lowered | lowered | lowered | `pgmout` | lowered | lowered | lowered | no |
| `bendout` |  | control | cc | - | yes | 18 | no | lowered | lowered | lowered | `bendout` | lowered | lowered | lowered | no |
| `touchout` |  | control | cc | - | yes | 18 | no | lowered | lowered | lowered | `touchout` | lowered | lowered | lowered | no |
| `polytouchout` |  | control | ccc | - | yes | 18 | no | lowered | lowered | lowered | `polytouchout` | lowered | lowered | lowered | no |
| `makenote` |  | control | ccc | cc | yes | 9 | no | lowered | lowered | lowered | `makenote 64 100` | lowered | lowered | lowered | no |
| `stripnote` |  | control | cc | cc | yes | 9 | no | lowered | lowered | lowered | `stripnote` | lowered | lowered | lowered | no |
| `poly` |  | control | cc | ccc | yes |  |  | lowered | lowered | lowered | `poly 4` | lowered | lowered | lowered | no |
| `bag` |  | control | cc | cc | no |  |  | refused | lowered | lowered | `bag` | refused | lowered | lowered | no |
| `random` |  | control | cc | c | yes | 4 | no | lowered | lowered | lowered | `random 10` | lowered | lowered | lowered | no |
| `loadbang` |  | control | - | c | yes | 15 | yes | lowered | lowered | lowered | `loadbang` | lowered | lowered | lowered | no |
| `namecanvas` |  | control | - | - | no |  |  | refused | refused | refused | `namecanvas p145n` | refused | refused | refused | yes |
| `cputime` |  | control | cc | c | no |  |  | refused | refused | refused | `cputime` | refused | refused | refused | yes |
| `realtime` |  | control | cc | c | no |  |  | refused | refused | refused | `realtime` | refused | refused | refused | yes |
| `oscparse` |  | control | c | cc | no |  |  | refused | refused | refused | `oscparse` | refused | refused | refused | yes |
| `oscformat` |  | control | c | c | no |  |  | refused | refused | refused | `oscformat` | refused | refused | refused | yes |
| `fudiparse` |  | control | c | c | no |  |  | refused | refused | refused | `fudiparse` | refused | refused | refused | yes |
| `fudiformat` |  | control | c | c | no |  |  | refused | refused | refused | `fudiformat` | refused | refused | refused | yes |
| `netsend` |  | control | c | cc | no |  |  | refused | refused | refused | `netsend` | refused | refused | refused | yes |
| `netreceive` |  | control | c | cc | no |  |  | refused | refused | refused | `netreceive` | refused | refused | refused | yes |
| `file` |  | control | cc | cc | no |  |  | refused | refused | refused | `file` | refused | refused | refused | yes |
| `text` |  | control | c | cc | no |  |  | refused | refused | refused | `text` | refused | lowered | lowered | no |
| `qlist` |  | control | c | cc | no |  |  | refused | refused | refused | `qlist` | refused | refused | refused | yes |
| `textfile` |  | control | c | cc | no |  |  | refused | refused | refused | `textfile` | refused | refused | refused | yes |
| `openpanel` |  | control | c | c | no |  |  | refused | lowered | lowered | `openpanel` | refused | lowered | lowered | no |
| `savepanel` |  | control | c | c | no |  |  | refused | refused | refused | `savepanel` | refused | refused | refused | yes |
| `key` |  | control | - | c | no |  |  | refused | lowered | lowered | `key` | refused | lowered | lowered | no |
| `keyup` |  | control | - | c | no |  |  | refused | lowered | lowered | `keyup` | refused | lowered | lowered | no |
| `keyname` |  | control | - | cc | no |  |  | refused | lowered | lowered | `keyname` | refused | lowered | lowered | no |
| `pdcontrol` |  | control | c | c | no |  |  | refused | refused | refused | `pdcontrol` | refused | refused | refused | yes |
| `scalar` |  | structure | c | c | no |  |  | refused | refused | refused | `scalar` | refused | refused | refused | yes |
| `expr` |  | control | c | c | yes |  |  | refused | refused | refused | `expr \$f1+1` | lowered | lowered | lowered | no |
| `expr~` |  | signal | s | s | yes |  |  | refused | refused | refused | `expr~ \$v1+1` | lowered | lowered | lowered | no |
| `fexpr~` |  | signal | s | s | no |  |  | refused | refused | refused | `fexpr~ \$x1[-1]+1` | refused | lowered | lowered | no |
| `+~` |  | signal | ss | s | yes | 1 | yes | lowered | lowered | lowered | `+~ 1` | lowered | lowered | lowered | no |
| `-~` |  | signal | ss | s | yes | 10 | no | lowered | lowered | lowered | `-~ 1` | lowered | lowered | lowered | no |
| `*~` |  | signal | ss | s | yes | 1 | yes | lowered | lowered | lowered | `*~ 0.5` | lowered | lowered | lowered | no |
| `/~` |  | signal | ss | s | yes | 10 | no | lowered | lowered | lowered | `/~ 2` | lowered | lowered | lowered | no |
| `max~` |  | signal | ss | s | yes | 10 | no | lowered | lowered | lowered | `max~ 0` | lowered | lowered | lowered | no |
| `min~` |  | signal | ss | s | yes | 10 | no | lowered | lowered | lowered | `min~ 0` | lowered | lowered | lowered | no |
| `log~` |  | signal | ss | s | no |  |  | refused | lowered | lowered | `log~ 2` | refused | lowered | lowered | no |
| `pow~` |  | signal | ss | s | yes |  |  | lowered | lowered | lowered | `pow~ 2` | lowered | lowered | lowered | no |
| `tabwrite~` |  | signal | s | - | yes |  |  | refused | lowered | lowered | `tabwrite~ p145t` | lowered | lowered | lowered | no |
| `tabplay~` |  | signal | c | sc | yes |  |  | refused | refused | refused | `tabplay~ p145t` | lowered | lowered | lowered | no |
| `tabread~` |  | signal | s | s | yes |  |  | refused | refused | refused | `tabread~ p145t` | lowered | lowered | lowered | no |
| `tabread4~` |  | signal | ss | s | yes |  |  | refused | refused | refused | `tabread4~ p145t` | lowered | lowered | lowered | no |
| `tabsend~` |  | signal | s | - | no |  |  | refused | lowered | lowered | `tabsend~ p145t` | refused | lowered | lowered | no |
| `tabreceive~` |  | signal | c | s | no |  |  | refused | refused | refused | `tabreceive~ p145t` | refused | lowered | lowered | no |
| `tabread` |  | control | c | c | yes | 14 | no | refused | refused | refused | `tabread p145t` | lowered | lowered | lowered | no |
| `tabread4` |  | control | c | c | no |  |  | refused | refused | refused | `tabread4 p145t` | refused | lowered | lowered | no |
| `tabwrite` |  | control | cc | - | yes | 14 | no | refused | refused | refused | `tabwrite p145t` | lowered | lowered | lowered | no |
| `sig~` |  | signal | c | s | yes | 3 | no | lowered | lowered | lowered | `sig~ 1` | lowered | lowered | lowered | no |
| `line~` |  | signal | cc | s | yes | 1 | no | lowered | lowered | lowered | `line~` | lowered | lowered | lowered | no |
| `vline~` |  | signal | ccc | s | no |  |  | refused | lowered | lowered | `vline~` | refused | lowered | lowered | no |
| `snapshot~` |  | signal | s | c | yes | 14 | no | lowered | lowered | lowered | `snapshot~` | lowered | lowered | lowered | no |
| `vsnapshot~` |  | signal | s | c | no |  |  | refused | lowered | lowered | `vsnapshot~` | refused | lowered | lowered | no |
| `env~` |  | signal | s | c | yes | 14 | no | lowered | lowered | lowered | `env~ 1024` | lowered | lowered | lowered | no |
| `threshold~` |  | signal | sc | cc | yes | 14 | no | refused | lowered | lowered | `threshold~ 0.5 10 0.1 10` | lowered | lowered | lowered | no |
| `dac~` |  | signal | ss | - | yes | 14 | no | lowered | lowered | lowered | `dac~ 1 2` | lowered | lowered | lowered | no |
| `adc~` |  | signal | c | ss | yes | 14 | yes | refused | refused | refused | `adc~ 1 2` | lowered | lowered | lowered | no |
| `delwrite~` |  | signal | s | - | yes | 13 | no | refused | refused | refused | `delwrite~ p145d 100` | lowered | lowered | lowered | no |
| `delread~` |  | signal | c | s | yes | 13 | no | refused | refused | refused | `delread~ p145d 10` | lowered | lowered | lowered | no |
| `delread4~` |  | signal | s | s | yes | 13 | no | refused | refused | refused | `delread4~ p145d` | lowered | lowered | lowered | no |
| `vd~` | delread4~ | signal | s | s | yes | 13 | no | refused | refused | refused | `vd~ p145d` | lowered | lowered | lowered | no |
| `fft~` |  | signal | ss | ss | no |  |  | refused | lowered | lowered | `fft~` | refused | lowered | lowered | no |
| `ifft~` |  | signal | ss | ss | no |  |  | refused | lowered | lowered | `ifft~` | refused | lowered | lowered | no |
| `rfft~` |  | signal | s | ss | no |  |  | refused | lowered | lowered | `rfft~` | refused | lowered | lowered | no |
| `rifft~` |  | signal | ss | s | no |  |  | refused | lowered | lowered | `rifft~` | refused | lowered | lowered | no |
| `framp~` |  | signal | ss | ss | no |  |  | refused | lowered | lowered | `framp~` | refused | lowered | lowered | no |
| `hip~` |  | signal | sc | s | yes | 3 | no | lowered | lowered | lowered | `hip~ 10` | lowered | lowered | lowered | no |
| `lop~` |  | signal | ss | s | yes | 1 | no | refused | lowered | lowered | `lop~ 1000` | refused | lowered | lowered | no |
| `bp~` |  | signal | scc | s | yes | 12 | no | refused | lowered | lowered | `bp~ 1000 5` | lowered | lowered | lowered | no |
| `biquad~` |  | signal | s | s | yes | 12 | no | lowered | lowered | lowered | `biquad~ 0 0 1 0 0` | lowered | lowered | lowered | no |
| `samphold~` |  | signal | ss | s | yes | 13 | no | lowered | lowered | lowered | `samphold~` | lowered | lowered | lowered | no |
| `rpole~` |  | signal | ss | s | yes | 12 | no | lowered | lowered | lowered | `rpole~ 0.9` | lowered | lowered | lowered | no |
| `rzero~` |  | signal | ss | s | yes | 12 | no | lowered | lowered | lowered | `rzero~ 0.9` | lowered | lowered | lowered | no |
| `rzero_rev~` |  | signal | ss | s | yes | 12 | no | lowered | lowered | lowered | `rzero_rev~ 0.9` | lowered | lowered | lowered | no |
| `cpole~` |  | signal | ssss | ss | yes | 12 | no | lowered | lowered | lowered | `cpole~ 0.9 0` | lowered | lowered | lowered | no |
| `czero~` |  | signal | ssss | ss | yes | 12 | no | lowered | lowered | lowered | `czero~ 0.9 0` | lowered | lowered | lowered | no |
| `czero_rev~` |  | signal | ssss | ss | yes | 12 | no | lowered | lowered | lowered | `czero_rev~ 0.9 0` | lowered | lowered | lowered | no |
| `slop~` |  | signal | ssssss | s | no |  |  | refused | lowered | lowered | `slop~` | refused | lowered | lowered | no |
| `send~` |  | signal | s | - | yes |  |  | refused | refused | refused | `send~ p145s` | lowered | lowered | lowered | no |
| `s~` | send~ | signal | s | - | yes | 13 | no | refused | refused | refused | `s~ p145s` | lowered | lowered | lowered | no |
| `receive~` |  | signal | c | s | yes |  |  | refused | refused | refused | `receive~ p145s` | lowered | lowered | lowered | no |
| `r~` | receive~ | signal | c | s | yes | 13 | no | refused | refused | refused | `r~ p145s` | lowered | lowered | lowered | no |
| `catch~` |  | signal | c | s | yes | 13 | no | refused | refused | refused | `catch~ p145c` | lowered | lowered | lowered | no |
| `throw~` |  | signal | s | - | yes | 13 | no | refused | refused | refused | `throw~ p145c` | lowered | lowered | lowered | no |
| `dbtorms~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `dbtorms~` | lowered | lowered | lowered | no |
| `rmstodb~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `rmstodb~` | lowered | lowered | lowered | no |
| `dbtopow~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `dbtopow~` | lowered | lowered | lowered | no |
| `powtodb~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `powtodb~` | lowered | lowered | lowered | no |
| `mtof~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `mtof~` | lowered | lowered | lowered | no |
| `ftom~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `ftom~` | lowered | lowered | lowered | no |
| `rsqrt~` |  | signal | s | s | yes |  |  | lowered | lowered | lowered | `rsqrt~` | lowered | lowered | lowered | no |
| `q8_rsqrt~` | rsqrt~ | signal | s | s | yes |  |  | lowered | lowered | lowered | `q8_rsqrt~` | lowered | lowered | lowered | no |
| `sqrt~` |  | signal | s | s | yes | 10 | no | lowered | lowered | lowered | `sqrt~` | lowered | lowered | lowered | no |
| `q8_sqrt~` | sqrt~ | signal | s | s | yes | 10 | no | lowered | lowered | lowered | `q8_sqrt~` | lowered | lowered | lowered | no |
| `wrap~` |  | signal | s | s | yes | 10 | no | lowered | lowered | lowered | `wrap~` | lowered | lowered | lowered | no |
| `exp~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `exp~` | lowered | lowered | lowered | no |
| `abs~` |  | signal | s | s | yes | 10 | no | lowered | lowered | lowered | `abs~` | lowered | lowered | lowered | no |
| `clip~` |  | signal | scc | s | yes | 10 | no | lowered | lowered | lowered | `clip~ -1 1` | lowered | lowered | lowered | no |
| `print~` |  | signal | s | - | no |  |  | refused | lowered | lowered | `print~ p145p` | refused | lowered | lowered | no |
| `bang~` |  | signal | c | c | yes | 16 | no | lowered | refused | refused | `bang~` | lowered | lowered | lowered | no |
| `snake_in~` |  | signal | ss | s | no |  |  | refused | refused | refused | `snake_in~` | refused | refused | refused | yes |
| `snake_out~` |  | signal | s | ss | no |  |  | refused | refused | refused | `snake_out~` | refused | refused | refused | yes |
| `snake~` |  | signal | ss | s | no |  |  | refused | refused | refused | `snake~` | refused | refused | refused | yes |
| `phasor~` |  | signal | sc | s | yes | 1 | no | refused | refused | refused | `phasor~ 440` | lowered | lowered | lowered | no |
| `cos~` |  | signal | s | s | yes | 11 | no | lowered | lowered | lowered | `cos~` | lowered | lowered | lowered | no |
| `osc~` |  | signal | sc | s | yes | 1 | no | lowered | lowered | lowered | `osc~ 440` | lowered | lowered | lowered | no |
| `vcf~` |  | signal | ssc | ss | yes | 13 | no | lowered | lowered | lowered | `vcf~ 1` | lowered | lowered | lowered | no |
| `noise~` |  | signal | c | s | yes | 4 | no | refused | refused | refused | `noise~` | lowered | lowered | lowered | no |
| `tabosc4~` |  | signal | sc | s | yes |  |  | refused | refused | refused | `tabosc4~ p145t` | lowered | lowered | lowered | no |
| `soundfiler` |  | control | c | cc | no |  |  | refused | refused | refused | `soundfiler` | refused | refused | refused | yes |
| `readsf~` |  | signal | c | sc | no |  |  | refused | refused | refused | `readsf~` | refused | refused | refused | yes |
| `writesf~` |  | signal | s | - | no |  |  | refused | refused | refused | `writesf~` | refused | refused | refused | yes |
| `block~` |  | signal | c | - | yes |  |  | refused | refused | refused | `block~ 64` | lowered | lowered | lowered | no |
| `switch~` |  | signal | c | - | no |  |  | refused | lowered | lowered | `switch~ 64` | refused | lowered | lowered | no |
| `samplerate~` |  | signal | c | c | yes |  |  | lowered | refused | refused | `samplerate~` | lowered | lowered | lowered | no |
| `libpd_receive` |  | control | c | - | no |  |  | refused | refused | refused | `libpd_receive` | refused | refused | refused | yes |
| `bob~` |  | extra | sss | s | no |  |  | refused | lowered | lowered | `bob~` | refused | lowered | lowered | no |
| `bonk~` |  | extra | s | cc | no |  |  | refused | refused | refused | `bonk~` | refused | refused | refused | yes |
| `choice` |  | extra | c | c | no |  |  | refused | lowered | lowered | `choice` | refused | lowered | lowered | no |
| `fiddle~` |  | extra | s | cccc | no |  |  | refused | refused | refused | `fiddle~` | refused | refused | refused | yes |
| `fiddle` | fiddle~ | extra | s | cccc | no |  |  | refused | refused | refused | `fiddle` | refused | refused | refused | yes |
| `loop~` |  | extra | ss | ss | no |  |  | refused | refused | refused | `loop~` | refused | refused | refused | yes |
| `lrshift~` |  | extra | s | s | no |  |  | refused | lowered | lowered | `lrshift~ 1` | refused | lowered | lowered | no |
| `pd~` |  | extra | ss | css | no |  |  | refused | refused | refused | `pd~` | refused | refused | refused | yes |
| `pique` |  | extra | c | c | no |  |  | refused | refused | refused | `pique` | refused | refused | refused | yes |
| `sigmund~` |  | extra | s | cc | no |  |  | refused | refused | refused | `sigmund~` | refused | refused | refused | yes |
| `stdout` |  | extra | c | - | no |  |  | refused | refused | refused | `stdout` | refused | refused | refused | yes |
| `bang` |  | control | c | c | yes | 4 | yes | lowered | lowered | lowered | `bang` | lowered | lowered | lowered | no |
| `float` |  | control | cc | c | yes | 1 | no | lowered | lowered | lowered | `float 0` | lowered | lowered | lowered | no |
| `symbol` |  | control | cc | c | yes | 4 | no | lowered | lowered | lowered | `symbol` | lowered | lowered | lowered | no |
| `list` |  | control | cc | c | yes |  |  | lowered | lowered | lowered | `list` | lowered | lowered | lowered | no |
| `array define` |  | control | c | c | no |  |  | refused | refused | refused | `array define p145a 64` | refused | refused | refused | yes |
| `array d` | array define | control | c | c | no |  |  | refused | refused | refused | `array d p145a 64` | refused | refused | refused | yes |
| `array size` |  | control | cc | c | no |  |  | refused | refused | refused | `array size p145t` | refused | lowered | lowered | no |
| `array sum` |  | control | ccc | c | no |  |  | refused | refused | refused | `array sum p145t` | refused | lowered | lowered | no |
| `array get` |  | control | ccc | c | no |  |  | refused | refused | refused | `array get p145t` | refused | lowered | lowered | no |
| `array set` |  | control | ccc | - | no |  |  | refused | refused | refused | `array set p145t` | refused | lowered | lowered | no |
| `array quantile` |  | control | cccc | c | no |  |  | refused | refused | refused | `array quantile p145t` | refused | lowered | lowered | no |
| `array random` |  | control | ccc | c | no |  |  | refused | refused | refused | `array random p145t` | refused | lowered | lowered | no |
| `array max` |  | control | ccc | cc | no |  |  | refused | refused | refused | `array max p145t` | refused | lowered | lowered | no |
| `array min` |  | control | ccc | cc | no |  |  | refused | refused | refused | `array min p145t` | refused | lowered | lowered | no |
| `file define` |  | control | - | - | no |  |  | refused | refused | refused | `file define` | refused | refused | refused | yes |
| `file handle` |  | control | cc | cc | no |  |  | refused | refused | refused | `file handle` | refused | refused | refused | yes |
| `file which` |  | control | c | cc | no |  |  | refused | refused | refused | `file which` | refused | refused | refused | yes |
| `file patchpath` |  | control | c | cc | no |  |  | refused | refused | refused | `file patchpath` | refused | refused | refused | yes |
| `file glob` |  | control | c | cc | no |  |  | refused | refused | refused | `file glob` | refused | refused | refused | yes |
| `file stat` |  | control | c | cc | no |  |  | refused | refused | refused | `file stat` | refused | refused | refused | yes |
| `file size` |  | control | c | cc | no |  |  | refused | refused | refused | `file size` | refused | refused | refused | yes |
| `file isfile` |  | control | c | cc | no |  |  | refused | refused | refused | `file isfile` | refused | refused | refused | yes |
| `file isdirectory` |  | control | c | cc | no |  |  | refused | refused | refused | `file isdirectory` | refused | refused | refused | yes |
| `file mkdir` |  | control | c | cc | no |  |  | refused | refused | refused | `file mkdir` | refused | refused | refused | yes |
| `file delete` |  | control | c | cc | no |  |  | refused | refused | refused | `file delete` | refused | refused | refused | yes |
| `file copy` |  | control | c | cc | no |  |  | refused | refused | refused | `file copy` | refused | refused | refused | yes |
| `file move` |  | control | c | cc | no |  |  | refused | refused | refused | `file move` | refused | refused | refused | yes |
| `file cwd` |  | control | c | cc | no |  |  | refused | refused | refused | `file cwd` | refused | refused | refused | yes |
| `file split` |  | control | c | cc | no |  |  | refused | refused | refused | `file split` | refused | refused | refused | yes |
| `file join` |  | control | c | cc | no |  |  | refused | refused | refused | `file join` | refused | refused | refused | yes |
| `file splitext` |  | control | c | cc | no |  |  | refused | refused | refused | `file splitext` | refused | refused | refused | yes |
| `file splitname` |  | control | c | cc | no |  |  | refused | refused | refused | `file splitname` | refused | refused | refused | yes |
| `file isabsolute` |  | control | c | cc | no |  |  | refused | refused | refused | `file isabsolute` | refused | refused | refused | yes |
| `file normalize` |  | control | c | cc | no |  |  | refused | refused | refused | `file normalize` | refused | refused | refused | yes |
| `list append` |  | control | cc | c | yes | 16 | no | lowered | lowered | lowered | `list append 1` | refused | lowered | lowered | no |
| `list prepend` |  | control | cc | c | yes | 16 | no | lowered | lowered | lowered | `list prepend 1` | refused | lowered | lowered | no |
| `list split` |  | control | cc | ccc | yes | 16 | no | lowered | lowered | lowered | `list split 1` | refused | lowered | lowered | no |
| `list trim` |  | control | c | c | yes | 16 | no | lowered | lowered | lowered | `list trim` | lowered | lowered | lowered | no |
| `list length` |  | control | c | c | yes | 16 | yes | lowered | lowered | lowered | `list length` | lowered | lowered | lowered | no |
| `list fromsymbol` |  | control | c | c | yes |  |  | lowered | lowered | lowered | `list fromsymbol` | refused | refused | refused | no |
| `list tosymbol` |  | control | c | c | yes |  |  | lowered | lowered | lowered | `list tosymbol` | refused | lowered | lowered | no |
| `list store` |  | control | cc | cc | yes | 16 | no | lowered | lowered | lowered | `list store 1` | refused | lowered | lowered | no |
| `scalar define` |  | structure | c | c | no |  |  | refused | refused | refused | `scalar define` | refused | refused | refused | yes |
| `scalar d` | scalar define | structure | c | c | no |  |  | refused | refused | refused | `scalar d` | refused | refused | refused | yes |
| `snake~ in` | snake_in~ | signal | ss | s | no |  |  | refused | refused | refused | `snake~ in` | refused | refused | refused | yes |
| `snake~ out` | snake_out~ | signal | s | ss | no |  |  | refused | refused | refused | `snake~ out` | refused | refused | refused | yes |
| `text define` |  | control | c | cc | no |  |  | refused | refused | refused | `text define p145x` | refused | lowered | lowered | no |
| `text d` | text define | control | c | cc | no |  |  | refused | refused | refused | `text d p145x` | refused | lowered | lowered | no |
| `text get` |  | control | cccc | cc | no |  |  | refused | refused | refused | `text get p145x` | refused | lowered | lowered | no |
| `text set` |  | control | cccc | - | no |  |  | refused | refused | refused | `text set p145x` | refused | lowered | lowered | no |
| `text insert` |  | control | ccc | - | no |  |  | refused | refused | refused | `text insert p145x` | refused | lowered | lowered | no |
| `text delete` |  | control | cc | - | no |  |  | refused | refused | refused | `text delete p145x` | refused | lowered | lowered | no |
| `text size` |  | control | cc | c | no |  |  | refused | refused | refused | `text size p145x` | refused | lowered | lowered | no |
| `text tolist` |  | control | cc | c | no |  |  | refused | refused | refused | `text tolist p145x` | refused | lowered | lowered | no |
| `text fromlist` |  | control | cc | - | no |  |  | refused | refused | refused | `text fromlist p145x` | refused | lowered | lowered | no |
| `text search` |  | control | cc | c | no |  |  | refused | refused | refused | `text search p145x` | refused | lowered | lowered | no |
| `text sequence` |  | control | cc | cc | no |  |  | refused | refused | refused | `text sequence p145x` | refused | lowered | lowered | no |

Refused in hvcc mode (176): `pd`, `page`, `savestate`, `my_canvas`, `nbx`, `my_numbox`, `hradio`, `vradio`, `rdb`, `radiobut`, `radiobutton`, `hdl`, `vdl`, `hsl`, `vsl`, `hslider`, `vslider`, `tgl`, `toggle`, `vu`, `inlet`, `inlet~`, `outlet`, `outlet~`, `struct`, `template`, `drawpolygon`, `drawcurve`, `filledpolygon`, `filledcurve`, `plot`, `drawtext`, `drawsymbol`, `drawnumber`, `pointer`, `vpointer`, `get`, `set`, `element`, `getsize`, `setsize`, `append`, `clone`, `trace`, `makefilename`, `fswap`, `value`, `v`, `array`, `table`, `sysexin`, `bag`, `namecanvas`, `cputime`, `realtime`, `oscparse`, `oscformat`, `fudiparse`, `fudiformat`, `netsend`, `netreceive`, `file`, `text`, `qlist`, `textfile`, `openpanel`, `savepanel`, `key`, `keyup`, `keyname`, `pdcontrol`, `scalar`, `expr`, `expr~`, `fexpr~`, `log~`, `tabwrite~`, `tabplay~`, `tabread~`, `tabread4~`, `tabsend~`, `tabreceive~`, `tabread`, `tabread4`, `tabwrite`, `vline~`, `vsnapshot~`, `threshold~`, `adc~`, `delwrite~`, `delread~`, `delread4~`, `vd~`, `fft~`, `ifft~`, `rfft~`, `rifft~`, `framp~`, `lop~`, `bp~`, `slop~`, `send~`, `s~`, `receive~`, `r~`, `catch~`, `throw~`, `print~`, `snake_in~`, `snake_out~`, `snake~`, `phasor~`, `noise~`, `tabosc4~`, `soundfiler`, `readsf~`, `writesf~`, `block~`, `switch~`, `libpd_receive`, `bob~`, `bonk~`, `choice`, `fiddle~`, `fiddle`, `loop~`, `lrshift~`, `pd~`, `pique`, `sigmund~`, `stdout`, `array define`, `array d`, `array size`, `array sum`, `array get`, `array set`, `array quantile`, `array random`, `array max`, `array min`, `file define`, `file handle`, `file which`, `file patchpath`, `file glob`, `file stat`, `file size`, `file isfile`, `file isdirectory`, `file mkdir`, `file delete`, `file copy`, `file move`, `file cwd`, `file split`, `file join`, `file splitext`, `file splitname`, `file isabsolute`, `file normalize`, `scalar define`, `scalar d`, `snake~ in`, `snake~ out`, `text define`, `text d`, `text get`, `text set`, `text insert`, `text delete`, `text size`, `text tolist`, `text fromlist`, `text search`, `text sequence`.

Refused in libpd mode (135): `pd`, `page`, `savestate`, `inlet`, `inlet~`, `outlet`, `outlet~`, `struct`, `template`, `drawpolygon`, `drawcurve`, `filledpolygon`, `filledcurve`, `plot`, `drawtext`, `drawsymbol`, `drawnumber`, `pointer`, `vpointer`, `get`, `set`, `element`, `getsize`, `setsize`, `append`, `clone`, `makefilename`, `value`, `v`, `array`, `table`, `sysexin`, `namecanvas`, `cputime`, `realtime`, `oscparse`, `oscformat`, `fudiparse`, `fudiformat`, `netsend`, `netreceive`, `file`, `text`, `qlist`, `textfile`, `savepanel`, `pdcontrol`, `scalar`, `expr`, `expr~`, `fexpr~`, `tabplay~`, `tabread~`, `tabread4~`, `tabreceive~`, `tabread`, `tabread4`, `tabwrite`, `adc~`, `delwrite~`, `delread~`, `delread4~`, `vd~`, `send~`, `s~`, `receive~`, `r~`, `catch~`, `throw~`, `bang~`, `snake_in~`, `snake_out~`, `snake~`, `phasor~`, `noise~`, `tabosc4~`, `soundfiler`, `readsf~`, `writesf~`, `block~`, `samplerate~`, `libpd_receive`, `bonk~`, `fiddle~`, `fiddle`, `loop~`, `pd~`, `pique`, `sigmund~`, `stdout`, `array define`, `array d`, `array size`, `array sum`, `array get`, `array set`, `array quantile`, `array random`, `array max`, `array min`, `file define`, `file handle`, `file which`, `file patchpath`, `file glob`, `file stat`, `file size`, `file isfile`, `file isdirectory`, `file mkdir`, `file delete`, `file copy`, `file move`, `file cwd`, `file split`, `file join`, `file splitext`, `file splitname`, `file isabsolute`, `file normalize`, `scalar define`, `scalar d`, `snake~ in`, `snake~ out`, `text define`, `text d`, `text get`, `text set`, `text insert`, `text delete`, `text size`, `text tolist`, `text fromlist`, `text search`, `text sequence`.

Refused in pdlang mode (135): `pd`, `page`, `savestate`, `inlet`, `inlet~`, `outlet`, `outlet~`, `struct`, `template`, `drawpolygon`, `drawcurve`, `filledpolygon`, `filledcurve`, `plot`, `drawtext`, `drawsymbol`, `drawnumber`, `pointer`, `vpointer`, `get`, `set`, `element`, `getsize`, `setsize`, `append`, `clone`, `makefilename`, `value`, `v`, `array`, `table`, `sysexin`, `namecanvas`, `cputime`, `realtime`, `oscparse`, `oscformat`, `fudiparse`, `fudiformat`, `netsend`, `netreceive`, `file`, `text`, `qlist`, `textfile`, `savepanel`, `pdcontrol`, `scalar`, `expr`, `expr~`, `fexpr~`, `tabplay~`, `tabread~`, `tabread4~`, `tabreceive~`, `tabread`, `tabread4`, `tabwrite`, `adc~`, `delwrite~`, `delread~`, `delread4~`, `vd~`, `send~`, `s~`, `receive~`, `r~`, `catch~`, `throw~`, `bang~`, `snake_in~`, `snake_out~`, `snake~`, `phasor~`, `noise~`, `tabosc4~`, `soundfiler`, `readsf~`, `writesf~`, `block~`, `samplerate~`, `libpd_receive`, `bonk~`, `fiddle~`, `fiddle`, `loop~`, `pd~`, `pique`, `sigmund~`, `stdout`, `array define`, `array d`, `array size`, `array sum`, `array get`, `array set`, `array quantile`, `array random`, `array max`, `array min`, `file define`, `file handle`, `file which`, `file patchpath`, `file glob`, `file stat`, `file size`, `file isfile`, `file isdirectory`, `file mkdir`, `file delete`, `file copy`, `file move`, `file cwd`, `file split`, `file join`, `file splitext`, `file splitname`, `file isabsolute`, `file normalize`, `scalar define`, `scalar d`, `snake~ in`, `snake~ out`, `text define`, `text d`, `text get`, `text set`, `text insert`, `text delete`, `text size`, `text tolist`, `text fromlist`, `text search`, `text sequence`.

Unknown in hvcc mode (0): none.

Unknown in libpd mode (0): none.

Unknown in pdlang mode (0): none.

Error in hvcc mode (0): none.

Error in libpd mode (0): none.

Error in pdlang mode (0): none.

Class gaps (78): `savestate`, `struct`, `template`, `drawpolygon`, `drawcurve`, `filledpolygon`, `filledcurve`, `plot`, `drawtext`, `drawsymbol`, `drawnumber`, `pointer`, `vpointer`, `get`, `set`, `element`, `getsize`, `setsize`, `append`, `clone`, `array`, `sysexin`, `namecanvas`, `cputime`, `realtime`, `oscparse`, `oscformat`, `fudiparse`, `fudiformat`, `netsend`, `netreceive`, `file`, `qlist`, `textfile`, `savepanel`, `pdcontrol`, `scalar`, `snake_in~`, `snake_out~`, `snake~`, `soundfiler`, `readsf~`, `writesf~`, `libpd_receive`, `bonk~`, `fiddle~`, `fiddle`, `loop~`, `pd~`, `pique`, `sigmund~`, `stdout`, `array define`, `array d`, `file define`, `file handle`, `file which`, `file patchpath`, `file glob`, `file stat`, `file size`, `file isfile`, `file isdirectory`, `file mkdir`, `file delete`, `file copy`, `file move`, `file cwd`, `file split`, `file join`, `file splitext`, `file splitname`, `file isabsolute`, `file normalize`, `scalar define`, `scalar d`, `snake~ in`, `snake~ out`.

First refusal per object, pdlang mode (the tsv has every mode):

- `pd`: `pd` (object 4): class `pd` is not lowered by pdlang yet (a vanilla Pd class)
- `page`: `page` (object 4): an unconnected, unnamed `page` box has no effect without input: dropped [-Werror,-Wdropped-box]
- `savestate`: `savestate` (object 4): class `savestate` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `inlet`: `inlet` (object 4): class `inlet` is not lowered by pdlang yet (a vanilla Pd class)
- `inlet~`: `inlet~` (object 4): an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds or reads it (the patch's audio goes through `adc~` and `dac~`)
- `outlet`: `outlet` (object 4): class `outlet` is not lowered by pdlang yet (a vanilla Pd class)
- `outlet~`: `outlet~` (object 4): an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds or reads it (the patch's audio goes through `adc~` and `dac~`)
- `struct`: `struct` (object 4): class `struct` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclude
- `template`: `template` (object 4): class `template` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exc
- `drawpolygon`: `drawpolygon` (object 4): class `drawpolygon` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md
- `drawcurve`: `drawcurve` (object 4): class `drawcurve` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "E
- `filledpolygon`: `filledpolygon` (object 4): class `filledpolygon` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOP
- `filledcurve`: `filledcurve` (object 4): class `filledcurve` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md
- `plot`: `plot` (object 4): class `plot` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `drawtext`: `drawtext` (object 4): class `drawtext` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exc
- `drawsymbol`: `drawsymbol` (object 4): class `drawsymbol` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, 
- `drawnumber`: `drawnumber` (object 4): class `drawnumber` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, 
- `pointer`: `pointer` (object 4): class `pointer` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclu
- `vpointer`: `vpointer` (object 4): class `vpointer` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exc
- `get`: `get` (object 4): class `get` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `set`: `set` (object 4): class `set` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `element`: `element` (object 4): class `element` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclu
- `getsize`: `getsize` (object 4): class `getsize` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclu
- `setsize`: `setsize` (object 4): class `setsize` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclu
- `append`: `append` (object 4): class `append` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclude
- `clone`: `clone` (object 4): class `clone` is not lowered by pdlang yet (a vanilla Pd class)
- `makefilename`: `makefilename` (object 4): a run-time input into `makefilename` whose values the queue's interval analysis does not bound to a finite set (a float that may be unbounded, NaN or past the int r
- `value`: `value` (object 4): a message other than a symbol into a nameless `value`'s name inlet is not lowered in libpd / pdlang mode
- `v`: `v` (object 4): a message other than a symbol into a nameless `value`'s name inlet is not lowered in libpd / pdlang mode
- `array`: `array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode
- `table`: `table` (object 4): class `table` is not lowered by pdlang except as an unconnected box with a name
- `sysexin`: `sysexin` (object 4): class `sysexin` is not lowered by pdlang yet (a vanilla Pd class)
- `namecanvas`: `namecanvas` (object 4): class `namecanvas` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `cputime`: `cputime` (object 4): class `cputime` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `realtime`: `realtime` (object 4): class `realtime` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `oscparse`: `oscparse` (object 4): class `oscparse` is not lowered by pdlang yet (a vanilla Pd class)
- `oscformat`: `oscformat` (object 4): class `oscformat` is not lowered by pdlang yet (a vanilla Pd class)
- `fudiparse`: `fudiparse` (object 4): class `fudiparse` is not lowered by pdlang yet (a vanilla Pd class)
- `fudiformat`: `fudiformat` (object 4): class `fudiformat` is not lowered by pdlang yet (a vanilla Pd class)
- `netsend`: `netsend` (object 4): class `netsend` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `netreceive`: `netreceive` (object 4): class `netreceive` is not lowered by pdlang: it needs sockets, a child process or wall-clock time, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `text`: `text` (object 4): a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a float, its field inlets a float, `text size` a bang or a float, `t
- `qlist`: `qlist` (object 4): class `qlist` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `textfile`: `textfile` (object 4): class `textfile` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `savepanel`: `savepanel` (object 4): class `savepanel` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `pdcontrol`: `pdcontrol` (object 4): class `pdcontrol` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `scalar`: `scalar` (object 4): class `scalar` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclude
- `expr`: `expr` (object 4): expr: an empty expression
- `expr~`: `expr~` (object 4): an empty expression
- `fexpr~`: `fexpr~` (object 4): an empty expression
- `tabplay~`: `tabplay~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `ta
- `tabread~`: `tabread~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `ta
- `tabread4~`: `tabread4~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `t
- `tabreceive~`: `tabreceive~` (object 4): pdlang lowers `tabreceive~` in libpd and pdlang mode only over a patch table that nothing writes: a message from object 0 reaches its inlet (its only method is `set`
- `tabread`: `tabread` (object 4): `tabread` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `tabread4`: `tabread4` (object 4): `tabread4` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `tabwrite`: `tabwrite` (object 4): `tabwrite` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `adc~`: adc~ (object 4) has an incoming connection (from object 0, inlet 0): pdlang does not lower a message into `adc~` (Pd's `adc~` takes `set` to choose its input channels, src/d_dac.c `adc_set`)
- `delwrite~`: delwrite~ (object 4) has no table name: `delwrite~ <name> <ms>` is required
- `delread~`: delread~ (object 4) has no table name: `delread~ <name> <ms>` is required
- `delread4~`: delread4~ (object 4) has no table name: `delread4~ <name>` is required
- `vd~`: vd~ (object 4) has no table name: `vd~ <name>` is required
- `send~`: send~ (object 4) has no name: an unnamed signal send/receive is not supported
- `s~`: s~ (object 4) has no name: an unnamed signal send/receive is not supported
- `receive~`: receive~ (object 4) has no name: an unnamed signal send/receive is not supported
- `r~`: r~ (object 4) has no name: an unnamed signal send/receive is not supported
- `catch~`: catch~ (object 4) has no name: an unnamed signal send/receive is not supported
- `throw~`: throw~ (object 4) has no name: an unnamed signal send/receive is not supported
- `bang~`: `bang~` (object 4): a message into this signal object (a `set` or a float into a signal table reader, say) is not lowered in a patch the run-time queue lowers in libpd / pdlang mode (from obj
- `snake_in~`: unsupported object class 'snake_in~': pdlang does not lower it yet
- `snake_out~`: unsupported object class 'snake_out~': pdlang does not lower it yet
- `snake~`: unsupported object class 'snake~': pdlang does not lower it yet
- `phasor~`: a control edge into a signal object the queue does not drive: `r` (object 0) outlet 0 -> `phasor~` (object 4) inlet 1
- `noise~`: noise~ (object 4) inlet 0 is connected (from object 0); the "set state" control inlet is out of the signal-graph scope
- `tabosc4~`: `tabosc4~` (object 4): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` in libpd and pdlang mode only over a patch table that is read-only or written by one message-driven `ta
- `soundfiler`: `soundfiler` (object 4): class `soundfiler` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `readsf~`: unsupported object class 'readsf~': pdlang does not lower it yet
- `writesf~`: `writesf~` (object 4): class `writesf~` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `block~`: `block~` (object 4): class `block~` is not lowered by pdlang except as an unconnected box
- `samplerate~`: `samplerate~` (object 4): takes a bang only: a float, symbol or list message into it (Pd posts an error) is not lowered
- `libpd_receive`: `libpd_receive` (object 4): class `libpd_receive` is not lowered by pdlang: it is libpd's own receive hook, not a Pd object, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded"
- `bonk~`: `bonk~` (object 4): class `bonk~` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")
- `fiddle~`: `fiddle~` (object 4): class `fiddle~` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")
- `fiddle`: `fiddle` (object 4): class `fiddle` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")
- `loop~`: unsupported object class 'loop~': pdlang does not lower it yet
- `pd~`: unsupported object class 'pd~': pdlang does not lower it yet
- `pique`: `pique` (object 4): class `pique` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")
- `sigmund~`: `sigmund~` (object 4): class `sigmund~` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")
- `stdout`: `stdout` (object 4): class `stdout` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")
- `array define`: `array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode
- `array d`: `array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode
- `array size`: `array` (object 4): `array size` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `array sum`: `array` (object 4): `array sum` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `array get`: `array` (object 4): `array get` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `array set`: `array` (object 4): `array set` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `array quantile`: `array` (object 4): `array quantile` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `array random`: `array` (object 4): `array random` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `array max`: `array` (object 4): `array max` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `array min`: `array` (object 4): `array min` with no table name (Pd's box then finds no table) is not lowered in libpd / pdlang mode
- `file define`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file handle`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file which`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file patchpath`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file glob`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file stat`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file size`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file isfile`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file isdirectory`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file mkdir`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file delete`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file copy`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file move`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file cwd`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file split`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file join`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file splitext`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file splitname`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file isabsolute`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file normalize`: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `scalar define`: `scalar` (object 4): class `scalar` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclude
- `scalar d`: `scalar` (object 4): class `scalar` is not lowered by pdlang: it draws data structures, which need the canvas and its scalars, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Exclude
- `snake~ in`: unsupported object class 'snake~': pdlang does not lower it yet
- `snake~ out`: unsupported object class 'snake~': pdlang does not lower it yet
- `text define`: `text` (object 4): a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a float, its field inlets a float, `text size` a bang or a float, `t
- `text d`: `text` (object 4): a message into a `text` box that vanilla Pd has no method for (it posts an error; `text get` takes only a float, its field inlets a float, `text size` a bang or a float, `t
- `text get`: `text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd's box then does nothing until its name inlet names one) is not lowered in libpd / pdlang m
- `text set`: `text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd's box then does nothing until its name inlet names one) is not lowered in libpd / pdlang m
- `text insert`: `text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd's box then does nothing until its name inlet names one) is not lowered in libpd / pdlang m
- `text delete`: `text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd's box then does nothing until its name inlet names one) is not lowered in libpd / pdlang m
- `text size`: `text` (object 4): a `text get` / `size` / `set` / `insert` / `delete` with no text name (vanilla Pd's box then does nothing until its name inlet names one) is not lowered in libpd / pdlang m
- `text tolist`: `text` (object 4): a `text tolist`, `text search` or `text sequence` with no text name (vanilla Pd's box then reads nothing until its name inlet names one) is not lowered in libpd / pdlang mo
- `text fromlist`: `text` (object 4): a `text fromlist` without a text name, or a list into it that holds a run-time symbol or a `$` atom or does not end in `;` or `,` (it writes the whole text from the list), 
- `text search`: `text` (object 4): a `text tolist`, `text search` or `text sequence` with no text name (vanilla Pd's box then reads nothing until its name inlet names one) is not lowered in libpd / pdlang mo
- `text sequence`: `text` (object 4): a `text tolist`, `text search` or `text sequence` with no text name (vanilla Pd's box then reads nothing until its name inlet names one) is not lowered in libpd / pdlang mo

First args-probe refusal per object, libpd mode (the tsv has every mode):

- `savestate` (`savestate`): refused: `savestate` (object 4): is not a supported control target
- `struct` (`struct`): refused: `struct` (object 4): is not a supported control target
- `template` (`template`): refused: `template` (object 4): is not a supported control target
- `drawpolygon` (`drawpolygon`): refused: `drawpolygon` (object 4): is not a supported control target
- `drawcurve` (`drawcurve`): refused: `drawcurve` (object 4): is not a supported control target
- `filledpolygon` (`filledpolygon`): refused: `filledpolygon` (object 4): is not a supported control target
- `filledcurve` (`filledcurve`): refused: `filledcurve` (object 4): is not a supported control target
- `plot` (`plot`): refused: `plot` (object 4): is not a supported control target
- `drawtext` (`drawtext`): refused: `drawtext` (object 4): is not a supported control target
- `drawsymbol` (`drawsymbol`): refused: `drawsymbol` (object 4): is not a supported control target
- `drawnumber` (`drawnumber`): refused: `drawnumber` (object 4): is not a supported control target
- `pointer` (`pointer`): refused: `pointer` (object 4): is not a supported control target
- `vpointer` (`vpointer`): refused: `vpointer` (object 4): is not a supported control target
- `get` (`get`): refused: `get` (object 4): is not a supported control target
- `set` (`set`): refused: `set` (object 4): is not a supported control target
- `element` (`element`): refused: `element` (object 4): is not a supported control target
- `getsize` (`getsize`): refused: `getsize` (object 4): is not a supported control target
- `setsize` (`setsize`): refused: `setsize` (object 4): is not a supported control target
- `append` (`append`): refused: `append` (object 4): is not a supported control target
- `clone` (`clone`): refused: `clone` (object 4): class `clone` is not lowered by pdlang yet (a vanilla Pd class)
- `until` (`until`): refused: `until` (object 4): a bang whose loop no bang into the right inlet stops within 100000 control messages at compile time (round 100000) is not supported by the static loadbang schedule (Pd loo
- `array` (`array`): refused: `array` (object 4): `array define` with no table name (Pd names it `table<k>`, which no reader can name) is not lowered in libpd / pdlang mode
- `sysexin` (`sysexin`): refused: `sysexin` (object 4): is not a supported control source (loadbang, msg, t, del, bng)
- `namecanvas` (`namecanvas p145n`): refused: `namecanvas` (object 4): class `namecanvas` is not lowered by pdlang: it needs the Pd editor, the keyboard or a dialog, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `cputime` (`cputime`): refused: `cputime` (object 4): a periodic / runtime-timed control object is outside the static loadbang schedule
- `realtime` (`realtime`): refused: `realtime` (object 4): a periodic / runtime-timed control object is outside the static loadbang schedule
- `oscparse` (`oscparse`): refused: `oscparse` (object 4): is not a supported control target
- `oscformat` (`oscformat`): refused: `oscformat` (object 4): is not a supported control target
- `fudiparse` (`fudiparse`): refused: `fudiparse` (object 4): is not a supported control target
- `fudiformat` (`fudiformat`): refused: `fudiformat` (object 4): is not a supported control target
- `netsend` (`netsend`): refused: `netsend` (object 4): is not a supported control target
- `netreceive` (`netreceive`): refused: `netreceive` (object 4): is not a supported control target
- `file` (`file`): refused: `file` (object 4): is not a supported control target
- `qlist` (`qlist`): refused: `qlist` (object 4): is not a supported control target
- `textfile` (`textfile`): refused: `textfile` (object 4): is not a supported control target
- `savepanel` (`savepanel`): refused: `savepanel` (object 4): is not a supported control target
- `pdcontrol` (`pdcontrol`): refused: `pdcontrol` (object 4): is not a supported control target
- `scalar` (`scalar`): refused: `scalar` (object 4): is not a supported control target
- `snake_in~` (`snake_in~`): refused: unsupported object class 'snake_in~': pdlang does not lower it yet
- `snake_out~` (`snake_out~`): refused: unsupported object class 'snake_out~': pdlang does not lower it yet
- `snake~` (`snake~`): refused: unsupported object class 'snake~': pdlang does not lower it yet
- `soundfiler` (`soundfiler`): refused: `soundfiler` (object 4): `soundfiler` has no method for `bang` (Pd: "no method"; only `read` is built)
- `readsf~` (`readsf~`): refused: signal edge from `readsf~` (object 4) into the control object `print` (object 5) inlet 0: control that reads a signal is outside the static loadbang schedule
- `writesf~` (`writesf~`): refused: `writesf~` (object 4): class `writesf~` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `libpd_receive` (`libpd_receive`): refused: `libpd_receive` (object 4): is not a supported control target
- `bonk~` (`bonk~`): refused: signal edge from `bonk~` (object 4) into the control object `print` (object 5) inlet 0: control that reads a signal is outside the static loadbang schedule
- `fiddle~` (`fiddle~`): refused: signal edge from `fiddle~` (object 4) into the control object `print` (object 5) inlet 0: control that reads a signal is outside the static loadbang schedule
- `fiddle` (`fiddle`): refused: `fiddle` (object 4): class `fiddle` is not lowered by pdlang yet: it is an `extra/` external bundled with Pd, deferred until the core objects are built (docs/VANILLA-SCOPE.md, "Deferred")
- `loop~` (`loop~`): refused: unsupported object class 'loop~': pdlang does not lower it yet
- `pd~` (`pd~`): refused: signal edge from `pd~` (object 4) into the control object `print` (object 5) inlet 0: control that reads a signal is outside the static loadbang schedule
- `pique` (`pique`): refused: `pique` (object 4): is not a supported control target
- `sigmund~` (`sigmund~`): refused: signal edge from `sigmund~` (object 4) into the control object `print` (object 5) inlet 0: control that reads a signal is outside the static loadbang schedule
- `stdout` (`stdout`): refused: `stdout` (object 4): is not a supported control target
- `array define` (`array define p145a 64`): refused: `array` (object 4): a connection from `array define`'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / pdlang mode
- `array d` (`array d p145a 64`): refused: `array` (object 4): a connection from `array define`'s outlet (a bang outputs a pointer to its table) is not lowered in libpd / pdlang mode
- `file define` (`file define`): refused: `file` (object 4): class `file` is not lowered by pdlang: it needs the file system, so it is outside pdlang's scope (docs/VANILLA-SCOPE.md, "Excluded")
- `file handle` (`file handle`): refused: `file` (object 4): is not a supported control target
- `file which` (`file which`): refused: `file` (object 4): is not a supported control target
- `file patchpath` (`file patchpath`): refused: `file` (object 4): is not a supported control target
- `file glob` (`file glob`): refused: `file` (object 4): is not a supported control target
- `file stat` (`file stat`): refused: `file` (object 4): is not a supported control target
- `file size` (`file size`): refused: `file` (object 4): is not a supported control target
- `file isfile` (`file isfile`): refused: `file` (object 4): is not a supported control target
- `file isdirectory` (`file isdirectory`): refused: `file` (object 4): is not a supported control target
- `file mkdir` (`file mkdir`): refused: `file` (object 4): is not a supported control target
- `file delete` (`file delete`): refused: `file` (object 4): is not a supported control target
- `file copy` (`file copy`): refused: `file` (object 4): is not a supported control target
- `file move` (`file move`): refused: `file` (object 4): is not a supported control target
- `file cwd` (`file cwd`): refused: `file` (object 4): is not a supported control target
- `file split` (`file split`): refused: `file` (object 4): is not a supported control target
- `file join` (`file join`): refused: `file` (object 4): is not a supported control target
- `file splitext` (`file splitext`): refused: `file` (object 4): is not a supported control target
- `file splitname` (`file splitname`): refused: `file` (object 4): is not a supported control target
- `file isabsolute` (`file isabsolute`): refused: `file` (object 4): is not a supported control target
- `file normalize` (`file normalize`): refused: `file` (object 4): is not a supported control target
- `list fromsymbol` (`list fromsymbol`): refused: `list` (object 4): `list fromsymbol`: a message other than a symbol, or a list led by one (vanilla Pd posts "list fromsymbol: no method for 'bang'"), is not modelled by the static loadbang sc
- `scalar define` (`scalar define`): refused: `scalar` (object 4): is not a supported control target
- `scalar d` (`scalar d`): refused: `scalar` (object 4): is not a supported control target
- `snake~ in` (`snake~ in`): refused: unsupported object class 'snake~': pdlang does not lower it yet
- `snake~ out` (`snake~ out`): refused: unsupported object class 'snake~': pdlang does not lower it yet

Not created (13; Pd's source names them, Pd does not create them as a box):

- `backtracer` (src/m_obj.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): backtracer / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `bindlist` (src/m_pd.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): bindlist / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `canvas` (src/g_canvas.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): canvas / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `canvasmaker` (src/m_class.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): canvasmaker / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `clone-inlet` (src/g_clone.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): clone-inlet / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `clone-outlet` (src/g_clone.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): clone-outlet / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `exprproxy` (src/x_vexp_if.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): exprproxy / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `gatom` (src/g_text.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): gatom / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `gfxstub` (src/x_gui.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): gfxstub / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `guiconnect` (src/g_guiconnect.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): guiconnect / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `message` (src/g_text.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): message / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `messresponder` (src/g_text.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): messresponder / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown
- `objectmaker` (src/m_class.c): found by the source scan only (a class_new with no creator: a class Pd uses internally); Pd: verbose(0): objectmaker / error: ... couldn't create; pdlang: hvcc unknown, libpd unknown, pdlang unknown

<!-- vanilla-0.56-5 end -->
