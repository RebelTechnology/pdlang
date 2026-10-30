# pdlang — Language Compliance Matrix

Owner: the JUDGE (Plan D13). An at-a-glance map of how much of hvcc's Pd object surface
(`core/hv2ir/HLang*.py`) pdlang covers, per object. Every status is one the judge reproduced
itself (C6). Evidence and commentary live in the PROGRESS rulings and `harness/evidence/`,
not here.

Last updated: cycle 63

## Legend

Parser (G3):
- `none` — not lowered; a patch using it is refused.
- `static` — handled only through the compile-time loadbang schedule (no runtime messages).
- `subset` — the forms in tested patches are lowered; every other form is refused with a hard error.
- `full` — every form hvcc accepts.

Native / Wasm (G1), against hvcc built natively (gcc) and with emcc (D54):
- `inf` — bit-identical. `<N> dB` — passes at ≥ 90 dB. `FAIL <N> dB` — below the bar.
- `libm <N> dB` — passes the C1 libm bar (libm maths instead of hvcc's approximation).
- `trace` — control output (print trace) line-exact against hvcc's golden.
- `via audio` — checked only through the signal output it drives.
- `—` — not lowered.

ARM (thumbv7em) is emitted and linked only (D16); every gated sweep row checks the link.

An object is compliant when Parser is `full` and both Native and Wasm pass.

## Signal objects

| Pd object | Role | Parser | Native | Wasm |
|---|---|---|---|---|
| `osc~` | cosine oscillator | subset | inf | inf |
| `phasor~` | sawtooth ramp | subset | inf | inf |
| `*~` `+~` `-~` `/~` | arithmetic | subset | inf | inf |
| `max~` `min~` | maximum / minimum | subset | inf | inf |
| `clip~` | clamp | subset | inf | inf |
| `wrap~` | fractional part | subset | inf | inf |
| `abs~` `exp~` `sqrt~` `q8_sqrt~` `cos~` | unary math | subset | inf | inf |
| `sig~` | constant to signal | subset | inf | inf |
| `noise~` | white noise | subset | inf | inf |
| `line~` | ramp generator | subset | inf | inf |
| `lop~` `hip~` `bp~` | low-pass / high-pass / band-pass | subset | inf | inf |
| `rpole~` `rzero~` `rzero_rev~` | raw real filters | subset | inf | inf |
| `cpole~` `czero~` `czero_rev~` | raw complex filters | subset | inf | inf |
| `biquad~` | 2-pole 2-zero filter | subset | inf | inf |
| `samphold~` | sample and hold | subset | inf | inf |
| `delwrite~` `delread~` | fixed delay | subset | inf | inf |
| `vd~` `delread4~` | variable delay | subset | inf | inf |
| `s~` `r~` | signal bus | subset | inf | inf |
| `throw~` `catch~` | summing bus | subset | inf | inf |
| `mtof~` `dbtopow~` `dbtorms~` | unit conversion | subset | inf | inf |
| `ftom~` `powtodb~` `rmstodb~` | unit conversion (log2) | subset | inf | inf |
| `dac~` | audio output | subset | inf | inf |
| `adc~` | audio input | subset | inf | inf |
| `inlet~` `outlet~` | sub-patch signal let | subset | inf | inf |
| `snapshot~` | signal to control | subset | trace | trace |
| `threshold~` | signal to control (Schmitt trigger) | subset | trace | trace |
| `lessthan~` `greaterthan~` `lessthaneq~` `greaterthaneq~` `equals~` `notequals~` | cyclone comparison | subset | trace | trace |
| `bitand~` `bitor~` `bitxor~` `bitnot~` | cyclone bitwise | subset | trace | trace |
| `sinx~` `cosx~` `tanx~` `asin~` `acos~` `atan~` `atan2~` `sinh~` `cosh~` `tanh~` | cyclone trigonometric | subset | trace | trace |
| `asinh~` `acosh~` `atanh~` `poltocar~` `cartopol~` | cyclone math (other) | subset | trace | trace |
| `bitsafe~` | cyclone NaN / inf guard | none | — | — |
| `env~` | envelope follower | none | — | — |
| `tabread~` `tabread4~` `tabwrite~` `tabplay~` `tabosc4~` | table I/O | none | — | — |
| `expr~` `fexpr~` | signal expression (Phase 5) | none | — | — |
| `lorenz~` | Lorenz attractor (OWL fork) | none | — | — |

## Control objects

| Pd object | Role | Parser | Native | Wasm |
|---|---|---|---|---|
| `loadbang` | init bang | static | via audio | via audio |
| `msg` (message box) | message | subset | via audio | via audio |
| `trigger`/`t` | ordered fan-out | static | via audio | via audio |
| `delay`/`del` | delay | subset | trace | trace |
| `pipe` | delayed message | subset | trace | trace |
| `print` | debug print | subset | trace | trace |
| `+` `-` `*` `/` `div` | arithmetic | subset | trace | trace |
| `send`/`s` `receive`/`r` | control bus | subset | trace | trace |
| `pow` `min` `max` `mod` `%` `atan2` | binary math | subset | trace | trace |
| `&&` `\|\|` `&` `\|` `<<` `>>` | logical / bitwise | subset | trace | trace |
| `>` `<` `==` `!=` `>=` `<=` | comparison | static | trace | trace |
| `sqrt` `abs` `exp` `log` `sin` `cos` `tan` `atan` `wrap` | unary math | subset | trace | trace |
| `float`/`f` `int`/`i` | storage | static | trace | trace |
| `symbol` | symbol storage | subset | trace | trace |
| `bang`/`b` | bang | static | trace | trace |
| `timer` | elapsed time | subset | trace | trace |
| `metro` | periodic bang | subset | trace | trace |
| `line` | control ramp | subset | trace | trace |
| `pack` `unpack` | list pack / unpack | static | trace | trace |
| `list` | list ops | subset | trace | trace |
| `until` | loop | static | trace | trace |
| `route` `select`/`sel` `moses` | routing | static | trace | trace |
| `spigot` `change` `swap` | gating | static | trace | trace |
| `clip` `mtof` `ftom` `dbtopow` `dbtorms` `powtodb` `rmstodb` | unit conversion | static | trace | trace |
| `random` | random | subset | trace | trace |
| `table` | control table | subset | trace | trace |
| `tabread` `tabwrite` | table I/O | subset | trace | trace |
| `tabhead` | table I/O | none | — | — |
| `makenote` `stripnote` | MIDI note helpers | subset | trace | trace |
| `tgl` | toggle | subset | trace | trace |
| `bng` | bang GUI | subset | trace | trace |
| `floatatom` | number box | subset | trace | trace |
| `symbolatom` | symbol box | subset | trace | trace |
| `nbx` `hsl` `vsl` `hradio` `vradio` `knob` | GUI value | subset | trace | trace |
| `notein` `ctlin` `bendin` `pgmin` `touchin` `polytouchin` | MIDI input | subset | trace | trace |
| `midiin` `midirealtimein` | raw MIDI input | subset | — | — |
| `noteout` `ctlout` `bendout` `pgmout` `touchout` `polytouchout` | MIDI output | subset | trace | trace |
| `midiout` | raw MIDI output | none | — | — |
| `expr` `if` | expression (Phase 5) | none | — | — |

## hvcc behaviours

| Behaviour | Status |
|---|---|
| Signal fan-in summed in hvcc's order | PASS |
| Fused multiply-add where hvcc fuses (`fma_replacement`) | PASS |
| Signed zero at `dac~` (`y + 0.0f`) | PASS |
| Control fan-out in `#X connect` file order | PASS |
| `#X declare` / `#X f` records take no object ordinal | PASS |
| Escaped space kept in one atom | PASS |
| Empty object box ignored | PASS |
| Unknown object class refused, connected or not | PASS |
| User abstractions found in hvcc's search order (patch dir, `declare -path`) | PASS |
| `$0` / `$N` creation arguments substituted per instance | PASS |
| Several loadbangs fire deeper first, then in instantiation order | PASS |
| `$0` / `$N` in `print` labels resolved | PASS |
| `#A` contents and table length as hvcc finalizes them | PASS |
| Table names public: one namespace across abstractions | PASS |
| GUI send / receive wired after every `#X connect` | PASS |
| GUI send / receive per sub-canvas and per abstraction instance | PASS |
| `tabread` clamps by its creation-argument table, also after `set` | PASS |
| Receive with no in-patch sender never fires, with a warning | PASS |
| `list store` `send` delivered at the next block, stamped with the sending block | PASS |
| Sub-patch `inlet~` carries a signal and messages (control half on outlet 1) | PASS |
| Signal lets ranked by x per canvas and flattened as pass-throughs (nested, fan-in, fan-out) | PASS |
| `snapshot~` reads the sample of its last message, output stamped one sample later | PASS |
| Several `snapshot~`s in one instant print in hvcc's signal (leaf post-order) order | PASS |
| Cyclone bitwise ops truncate each operand to int; a message into their `inlet~` is dropped | PASS |
| Cyclone `asin~` `acos~` `acosh~` `atanh~` map NaN / ±inf to 0; the other trig ops pass ±inf through | PASS |
| A control-only inlet of a cyclone comparison becomes a `var` (pd2hv) | PASS |
| Host message input queued at hvcc's timestamp, after the loadbang, in send order | PASS |
| MIDI input libs/pd quirks: channel filter, `pgmin` + 1, channel outlet `max 1` | PASS |
| Host output: an extern `@hv_param` send reaches the host hook, then in-patch receivers | PASS |
| Host parameters (`@hv_param` `@hv_event` `@raw` `@owl`): host-driven, no default sent at init, no clamping | PASS |
| A control-only vanilla signal binop inlet becomes a `var` (pd2hv; `fc` var = the arg), queued value applied before its sample | PASS |
| A queued value into `osc~`'s frequency updates the increment and keeps the phase | PASS |
| In-patch run-time control (`metro`, `del`) drives a signal binop var / `osc~` frequency without a host parameter | PASS |
| Run-time control binops / unops as hvcc's C: integer `mod` `%` `div` on truncated operands, libm transcendentals | PASS |
| Audio input read per sample before the signal functions; input count = the highest `adc~` channel, a missing channel reads 0 | PASS |
| `random` on the run-time queue seeded with the `cRandom_init` seed hvcc baked into its build | PASS |
| Run-time `line~` messages as HvSignalLine (a new ramp starts from x + m; a 0 ms ramp holds one sample) | PASS |
| A run-time `bp~` centre frequency recomputes the biquad coefficients through bp~.pd's f32 chain | PASS |
| Parameter descriptor = hvcc's metadata (attributes, `@owl` defaults, unconnected externs dropped) | PASS |
| MIDI output libs/pd quirks: channel − 1 clamped at 0, `bendout` + 8192, `pgmout` − 1 | PASS |
| Persistent-state ABI (`render-emit-ctx`) identical to `pdlang_render` | PASS |
| ARM hard-float ABI (AAPCS-VFP, FPv4-SP-D16) | links |

## Rollup

| Metric | Count |
|---|---|
| Signal objects lowered (`subset` or `static`) | 74 of 84 listed |
| Signal objects `inf` on native and wasm | 47 |
| Control objects lowered (`static` or `subset`) | 89 |
| hvcc verbatim `tests/test_control.py` vectors passing native + wasm (trace) | 99 of 108 |
| hvcc verbatim `tests/test_midi.py` vectors passing native + wasm (trace) | 13 of 14 |
| hvcc verbatim `tests/test_midi_out.py` non-skipped vectors passing native + wasm (trace) | 13 of 13 |
| hvcc verbatim `tests/test_signal_cyclone.py` non-skipped vectors passing native + wasm (trace) | 12 of 13 |
| hvcc verbatim `tests/pd/signal/*.pd` passing native + wasm | 12 |
| hvcc verbatim `tests/pd/speed/*.pd` passing native + wasm (audio) | 2 |
| OwlProgram patches passing native + wasm (audio + trace) | 3 |
| Objects with Parser `full` | 0 |
| Objects fully compliant | 0 |

## Maintenance protocol (judge)

1. Once per judge wake, after verifying the cycle, edit the rows whose status your own
   reproduced evidence changed (C6). Add a row when an object is first touched.
2. Set "Last updated" to the current cycle. That one line is the only history in this file.
3. Cells hold legend values or a short role, nothing else: no notes, numbers of patches,
   cycle references, explanations or retained old text. Keep every table row under
   160 characters.
4. Narrative, evidence and per-cycle detail go in your PROGRESS ruling and
   `harness/evidence/`; known limitations go in BACKLOG.md; risks in PLAN.md.
5. A regression is `FAIL <N> dB` in the cell (never a silent downgrade to `none`); its
   hypothesis goes in the ruling and a PLAN risk.
6. Derive the Rollup counts from the tables every time you edit them.
7. The row set follows hvcc `core/hv2ir/HLang*.py`; reconcile it when hvcc moves.
