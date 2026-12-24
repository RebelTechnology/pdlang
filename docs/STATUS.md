# pdlang — Project Status

An at-a-glance map of how much of hvcc's Pd object surface (`core/hv2ir/HLang*.py`) pdlang
covers, per object. A change that moves an object's status edits its row in the same commit
(protocol at the end). Evidence and commentary do not go here.

Last updated: 2026-12-23

## Legend

Parser:
- `none` — not lowered; a patch using it is refused.
- `static` — handled only through the compile-time loadbang schedule (no runtime messages).
- `subset` — the forms in tested patches are lowered; every other form is refused with a hard error.
- `full` — every form hvcc accepts.

Native / Wasm, against hvcc built natively (gcc) and with emcc:
- `inf` — bit-identical. `<N> dB` — passes at ≥ 90 dB. `FAIL <N> dB` — below the bar.
- `libm <N> dB` — passes the libm bar (libm maths instead of hvcc's approximation).
- `trace` — control output (print trace) line-exact against hvcc's golden.
- `FAIL trace` — a lowered form compiles but its control output differs from hvcc's golden.
- `via audio` — checked only through the signal output it drives.
- `pd only` — lowered in libpd / pdlang mode and checked against vanilla Pd there; refused in hvcc mode (hvcc has no
  such object, or pdlang does not lower hvcc's form yet), except `tabplay~`, which hvcc mode lowers as Pd's class (a
  vanilla row of `docs/DESIGN-compat.md`) and judges against libpd.
- `—` — not lowered.

ARM (thumbv7em) is emitted and linked only; every gated sweep row checks the link.

An object is compliant when Parser is `full` and both Native and Wasm pass.

## Signal objects

| Pd object | Role | Parser | Native | Wasm |
|---|---|---|---|---|
| `osc~` | cosine oscillator | subset | inf | inf |
| `phasor~` | sawtooth ramp | subset | inf | inf |
| `*~` `+~` | arithmetic | full | inf | inf |
| `-~` `/~` | arithmetic | full | inf | inf |
| `max~` `min~` | maximum / minimum | full | inf | inf |
| `pow~` | power | subset | 171 dB | 171 dB |
| `log~` | logarithm to a base | subset | pd only | pd only |
| `slop~` | slewing low-pass | subset | pd only | pd only |
| `fft~` `ifft~` | complex transform over the tick | subset | pd only | pd only |
| `rfft~` `rifft~` | real transform over the tick, half spectrum | subset | pd only | pd only |
| `framp~` | frequency and amplitude of each spectrum bin | subset | pd only | pd only |
| `lrshift~` | shift the tick by N samples, a C external run by the externals runtime | subset | pd only | pd only |
| `bob~` | Moog-style ladder low-pass over three signal inlets, a C external run by the externals runtime | subset | via audio | — |
| `loop~` | phase and held window of a loop over a window of samples, a C external run by the externals runtime | subset | pd only | pd only |
| `sigmund~` | pitch and envelope by sinusoidal analysis over Pd's FFT, a C external run by the externals runtime (an analysis of 4096 points or more not for thumbv7em) | subset | pd only | pd only |
| `fiddle~` `fiddle` | pitch, attack and envelope by Puckette's fiddle analysis over Pd's FFT, a C external run by the externals runtime (not for thumbv7em) | subset | pd only | pd only |
| `bonk~` | attack detection over a filter bank, a C external run by the externals runtime (every creation flag) | subset | pd only | pd only |
| `pique` | the peaks of a spectrum two tables hold, a C external run by the externals runtime (tables a message names as constants, saved or filled by one `tabwrite~`) | subset | pd only | pd only |
| `atodb~` | amplitude to dB, floored at -999, cyclone's C via --ext-path | subset | via audio | — |
| `dbtoa~` | dB to amplitude, cyclone's C via --ext-path | subset | via audio | — |
| `delta~` | difference from the previous sample, kept across ticks, cyclone's C via --ext-path | subset | via audio | — |
| `phasewrap~` | phase wrapped into the range -pi to pi, cyclone's C via --ext-path | subset | via audio | — |
| `trunc~` | fraction dropped towards zero, cyclone's C via --ext-path | subset | via audio | — |
| `maximum~` | the larger of the input and the second inlet's scalar (creation argument), cyclone's C via --ext-path | subset | via audio | — |
| `minimum~` | the smaller of the input and the second inlet's scalar (creation argument), cyclone's C via --ext-path | subset | via audio | — |
| `rdiv~` | the second inlet's scalar (creation argument) divided by the input, 0 for 0, cyclone's C via --ext-path | subset | via audio | — |
| `rminus~` | the second inlet's scalar (creation argument) minus the input, cyclone's C via --ext-path | subset | via audio | — |
| `modulo~` | the input modulo the second inlet's scalar (creation argument), 0 for 0, cyclone's C via --ext-path | subset | via audio | — |
| `Pow~` | the second inlet's scalar (creation argument) to the power of the input, cyclone's C via --ext-path | subset | via audio | — |
| `downsamp~` | sample and hold every N samples, N the creation argument (at least 1), cyclone's C via --ext-path | subset | via audio | — |
| `Clip~` | the input limited to a low and a high bound (creation arguments), cyclone's C via --ext-path | subset | via audio | — |
| `thresh~` | Schmitt trigger with low and high thresholds (creation arguments), cyclone's C via --ext-path | subset | via audio | — |
| `degrade~` | sample-rate and bit-depth reduction (creation arguments, defaults 1 and 24), cyclone's C via --ext-path | subset | via audio | — |
| `zerox~` | zero-crossing count and marker (two signal outlets, creation volume), cyclone's C via --ext-path | subset | via audio | — |
| `avg~` | mean of the input's absolute value since the last `bang`, a float out, cyclone's C via --ext-path | subset | pd only | pd only |
| `peakamp~` | peak of the input's absolute value, a float out on a clock or a `bang`, cyclone's C via --ext-path | subset | pd only | pd only |
| `onepole~` | one-pole low-pass, cutoff in Hz (argument or signal), cyclone's C via --ext-path | subset | via audio | — |
| `lores~` | resonant low-pass, cutoff signal and resonance, cyclone's C via --ext-path | subset | via audio | — |
| `reson~` | resonant band-pass, gain, centre frequency and Q, cyclone's C via --ext-path | subset | via audio | — |
| `phaseshift~` | allpass phase shifter at a frequency and Q, cyclone's C via --ext-path | subset | via audio | — |
| `deltaclip~` | limits the change from the previous sample between two bounds, cyclone's C via --ext-path | subset | via audio | — |
| `round~` | rounds to the nearest multiple of its argument, cyclone's C via --ext-path | subset | via audio | — |
| `cross~` | two-way crossover, low and high outlets at a cutoff, cyclone's C via --ext-path | subset | via audio | — |
| `triangle~` | triangle wave from a 0 to 1 phase ramp, the peak position a scalar, cyclone's C via --ext-path | subset | via audio | — |
| `svf~` | state-variable filter, four signal outlets (low, high, band, notch), cyclone's C via --ext-path | subset | via audio | — |
| `scale~` | maps an input range onto an output range through an exponent, cyclone's C via --ext-path | subset | via audio | — |
| `trapezoid~` | trapezoid wave from a 0 to 1 phase ramp, rise and fall fractions as scalars, cyclone's C via --ext-path | subset | via audio | — |
| `change~` | +1, -1 or 0 for a rise, fall or no change, cyclone's C via --ext-path; a float into the main inlet is refused | subset | via audio | — |
| `overdrive~` | soft clip by a drive (argument or signal), cyclone's C via --ext-path; a float into the main inlet refused | subset | via audio | — |
| `mstosamps~` | milliseconds to samples, cyclone's C via --ext-path; a main-inlet float and the control outlet refused | subset | via audio | — |
| `sampstoms~` | samples to milliseconds, cyclone's C via --ext-path; a main-inlet float and the control outlet refused | subset | via audio | — |
| `index~` | a table read at a signal index, cyclone's C via --ext-path; its name a constant, a message into an inlet refused | subset | pd only | pd only |
| `lookup~` | a table read as a transfer function, cyclone's C via --ext-path; its name a constant | subset | pd only | pd only |
| `buffir~` | FIR filter over a table's points, cyclone's C via --ext-path; its name a constant | subset | pd only | pd only |
| `wave~` | a table read over a phase window, cyclone's C via --ext-path; its name a constant, one signal outlet | subset | pd only | pd only |
| `cycle~` | oscillator over a copy of a table, cyclone's C via --ext-path; its name a constant | subset | pd only | pd only |
| `clip~` | clamp | subset | inf | inf |
| `wrap~` | fractional part | subset | inf | inf |
| `abs~` `exp~` `sqrt~` `q8_sqrt~` `cos~` | unary math | subset | inf | inf |
| `rsqrt~` `q8_rsqrt~` | reciprocal square root (libpd / pdlang mode Pd's double `1./sqrt`, `prsq_*` rows) | subset | inf | inf |
| `sig~` | constant to signal | subset | inf | inf |
| `noise~` | white noise | subset | inf | inf |
| `line~` | ramp generator | subset | inf | inf |
| `vline~` | sub-sample ramp generator, a list of delayed segments | subset | pd only | pd only |
| `lop~` `hip~` | low-pass / high-pass | subset | inf | inf |
| `bp~` | band-pass (hvcc mode bp~.pd's biquad chain; libpd / pdlang mode Pd's `sigbp`, a float into inlet 0 its scalar, p340) | subset | inf | inf |
| `rpole~` `rzero~` `rzero_rev~` | raw real filters | full | inf | inf |
| `cpole~` `czero~` `czero_rev~` | raw complex filters | subset | inf | inf |
| `vcf~` | voltage-controlled band-pass filter (libpd / pdlang mode: a float into inlet 0 / 1 is its scalar, p340) | subset | inf | inf |
| `biquad~` | 2-pole 2-zero filter | subset | inf | inf |
| `samphold~` | sample and hold (libpd / pdlang mode: a float into inlet 0 / 1 is its scalar, p340) | full | inf | inf |
| `delwrite~` `delread~` | delay line, the delay a creation argument or a message (hvcc mode: hvcc's re-seek from the table head) | subset | inf | inf |
| `vd~` `delread4~` | variable delay | full | inf | inf |
| `s~` `r~` | signal bus; an `r~` with no connected `s~` reads zero in the pd modes; a load-time `set` re-targets an `r~` | subset | inf | inf |
| `throw~` `catch~` | summing bus; a `catch~` with no connected `throw~` outputs zero in the pd modes; a load-time `set` names a `throw~` | subset | inf | inf |
| `mtof~` `dbtopow~` `dbtorms~` | unit conversion | subset | inf | inf |
| `ftom~` `powtodb~` `rmstodb~` | unit conversion (log2) | subset | inf | inf |
| `dac~` | audio output | subset | inf | inf |
| `adc~` | audio input | full | inf | inf |
| `inlet~` `outlet~` | sub-patch signal let | subset | inf | inf |
| `snapshot~` | signal to control | subset | trace | trace |
| `vsnapshot~` | signal to control, the previous tick's block read at a message's own time | subset | pd only | pd only |
| `print~` | signal to console, the tick's block as nine lines, a bang or a float arms it | subset | pd only | pd only |
| `threshold~` | signal to control (Schmitt trigger) | subset | trace | trace |
| `lessthan~` `greaterthan~` `lessthaneq~` `greaterthaneq~` `equals~` `notequals~` | cyclone comparison | full | inf | inf |
| `bitand~` `bitor~` `bitxor~` `bitnot~` | cyclone bitwise | full | inf | inf |
| `sinx~` `cosx~` `tanx~` `asin~` `acos~` `atan~` `atan2~` `sinh~` `cosh~` `tanh~` | cyclone trigonometric | subset | trace | trace |
| `asinh~` `acosh~` `atanh~` `poltocar~` `cartopol~` | cyclone math (other) | subset | trace | trace |
| `bitsafe~` | cyclone NaN / inf guard | full | trace | trace |
| `env~` | envelope follower | full | trace | trace |
| `tabread~` `tabread4~` | table read | subset | inf | inf |
| `tabwrite~` | table write (message-driven, one writer per table) | subset | inf | inf |
| `tabosc4~` | wavetable oscillator (hvcc: linear over n - 2 segments; Pd: a table of 2^k + 3 points) | subset | inf | inf |
| `tabplay~` | table playback (message-driven, readers first in Pd's DSP order; Pd's class in hvcc mode too) | subset | pd only | pd only |
| `tabreceive~` | table copy (first 64 points a tick, N in `block~ N`; read-only, one `tabsend~` / `tabwrite~`, control writes) | subset | pd only | pd only |
| `tabsend~` | table write (64 samples a tick, N in `block~ N`; a table only `tabreceive~` / a control `tabread` reads) | subset | pd only | pd only |
| `switch~` | canvas DSP on / off (reblocking: a sub-patch's, by a power-of-two period, overlap 1, 2 or 4, or below one tick) | subset | pd only | pd only |
| `expr~` | signal expression | subset | trace | trace |
| `fexpr~` | signal expression with history | subset | pd only | pd only |
| `lorenz~` | Lorenz attractor (OWL fork) | none | — | — |

## Control objects

| Pd object | Role | Parser | Native | Wasm |
|---|---|---|---|---|
| `loadbang` | init bang | full | trace | trace |
| `msg` (message box) | message | subset | via audio | via audio |
| `trigger`/`t` | ordered fan-out | static | trace | trace |
| `delay`/`del` | delay | subset | trace | trace |
| `pipe` | delayed message | subset | trace | trace |
| `print` | debug print | full | trace | trace |
| `+` `*` `/` | arithmetic | full | trace | trace |
| `-` `div` | arithmetic | subset | trace | trace |
| `send`/`s` `receive`/`r` | control bus (libpd / pdlang: receivers called newest-created first, Pd's `pd_bind`) | subset | trace | trace |
| `pow` `mod` `%` | binary math | full | trace | trace |
| `min` `max` `atan2` | binary math | subset | trace | trace |
| `&&` `\|\|` | logical | full | trace | trace |
| `&` `\|` `<<` `>>` | bitwise | subset | trace | trace |
| `>` `<` `==` `!=` `>=` `<=` | comparison | full | trace | trace |
| `sqrt` `abs` `exp` `sin` `cos` `tan` `atan` `wrap` | unary math | subset | trace | trace |
| `log` | logarithm (libpd / pdlang: Pd's binop, a base inlet and creation argument) | subset | trace | trace |
| `float`/`f` `int`/`i` | storage, also into signal objects (`sig~`, `osc~`, a `*~` inlet) | static | trace | trace |
| `symbol` | symbol storage (libpd / pdlang: a symbol value at load on the static schedule, with `pack s`, `$k`, `set`) | subset | trace | trace |
| `value`/`v` | shared named float | subset | pd only | pd only |
| `bag` | list of floats (add / remove by velocity, `-u`, count, flush; at most 32 elements) | subset | pd only | pd only |
| `choice` | best of the stored templates for a list, Pd's extra C run by the externals runtime as methods on the queue | subset | pd only | pd only |
| `acos` | arc cosine of a float, cyclone's C via --ext-path, methods on the queue | subset | pd only | pd only |
| `asin` | arc sine of a float, cyclone's C via --ext-path, methods on the queue | subset | pd only | pd only |
| `acosh` | inverse hyperbolic cosine of a float, cyclone's C via --ext-path, methods on the queue | subset | pd only | pd only |
| `asinh` | inverse hyperbolic sine of a float, cyclone's C via --ext-path, methods on the queue | subset | pd only | pd only |
| `atanh` | inverse hyperbolic tangent of a float, cyclone's C via --ext-path, methods on the queue | subset | pd only | pd only |
| `cosh` | hyperbolic cosine of a float, cyclone's C via --ext-path, methods on the queue | subset | pd only | pd only |
| `sinh` | hyperbolic sine of a float, cyclone's C via --ext-path, methods on the queue | subset | pd only | pd only |
| `rdiv` | the right inlet's value (creation argument or a float into it) divided by a float, cyclone's C via --ext-path | subset | pd only | pd only |
| `rminus` | the right inlet's value (creation argument or a float into it) minus a float, cyclone's C via --ext-path | subset | pd only | pd only |
| `mean` | running mean of floats and lists, count and mean out, cyclone's C via --ext-path on the queue | subset | pd only | pd only |
| `accum` | running total (add, multiply, set, bang), cyclone's C via --ext-path on the queue | subset | pd only | pd only |
| `peak` | largest float so far, three outlets in the order 2, 1, 0, cyclone's C via --ext-path on the queue | subset | pd only | pd only |
| `trough` | smallest float so far, three outlets in the order 2, 1, 0, cyclone's C via --ext-path on the queue | subset | pd only | pd only |
| `poltocar` | amplitude, phase in the right inlet: sin out of outlet 1, then cos out of outlet 0, cyclone's C via --ext-path | subset | pd only | pd only |
| `cartopol` | real, imaginary (right inlet): angle out of outlet 1, then magnitude out of outlet 0, cyclone's C via --ext-path | subset | pd only | pd only |
| `split` | a float in [min, max] (right inlets) out of outlet 0, else outlet 1, as an int (+-2^31), cyclone's C via --ext-path | subset | pd only | pd only |
| `maximum` | largest of a float or list (up to 256) and the right inlet: index out of 1, then value, cyclone's C via --ext-path | subset | pd only | pd only |
| `minimum` | smallest of a float or list (up to 256) and the right inlet: index out of 1, then value, cyclone's C via --ext-path | subset | pd only | pd only |
| `linedrive` | a float out as a list [value delay], clipped or curved to the maximum output, cyclone's C via --ext-path | subset | pd only | pd only |
| `scale` | a float or bang mapped between two ranges (five right inlets), out as a list of 1, cyclone's C via --ext-path | subset | pd only | pd only |
| `onebang` | one bang, left when open, right when closed; a constant symbol or anything message too, cyclone's C via --ext-path | subset | pd only | pd only |
| `listfunnel` | each atom out as a list [index atom], constant names sent on as constants, cyclone's C via --ext-path | subset | pd only | pd only |
| `break` | a message cut before each name its creation symbol starts, each part sent on, ELSE's C via --ext-path | subset | pd only | pd only |
| `hot` | the last message of each inlet, all sent on any later message, ELSE's C via --ext-path | subset | pd only | pd only |
| `limit` | a message at most every n ms, the last held one sent from its clock, ELSE's C via --ext-path | subset | pd only | pd only |
| `robin` | each message out of the next outlet in turn, whole, names too, ELSE's C via --ext-path | subset | pd only | pd only |
| `router` | each message out of the outlet the right inlet names, whole, names too, ELSE's C via --ext-path | subset | pd only | pd only |
| `changed` | a message out of outlet 0 when it differs from the last, else 1; a bang sends the last, ELSE's C via --ext-path | subset | pd only | pd only |
| `delace` | a list dealt atom by atom to its outlets, constant names too, ELSE's C via --ext-path | subset | pd only | pd only |
| `unmerge` | a list cut in groups, one an outlet, the rest out of the last, constant names too, ELSE's C via --ext-path | subset | pd only | pd only |
| `listspread` | each atom of a list out of its own outlet, a constant name as a symbol, ELSE's C via --ext-path | subset | pd only | pd only |
| `bang`/`b` | bang | full | trace | trace |
| `timer` | elapsed time | subset | trace | trace |
| `metro` | periodic bang | subset | trace | trace |
| `line` | control ramp | full | trace | trace |
| `pack` | list pack, also into signal objects through `unpack` (float slots; hvcc mode a list into `sig~`, `osc~` too) | static | trace | trace |
| `unpack` | list unpack (pd modes, queue and static: float and symbol slots), also into signal objects (`sig~`, `osc~`, a `*~` inlet) | full | trace | trace |
| `list` | append prepend split trim length store; all but store into signals, the queue (pd modes: any args, run-time right inlet) | subset | trace | trace |
| `until` | loop; libpd / pdlang mode Pd's on the static schedule and the run-time queue (a count, a bang until stopped) | subset | trace | trace |
| `route` `select`/`sel` | routing, also into signal objects (`sig~`, `osc~`, a `*~` inlet); pd modes: route by type (`float` `list`..) | full | trace | trace |
| `moses` | routing, also into signal objects (`sig~`, `osc~`, a `*~` inlet) | static | trace | trace |
| `spigot` | gating, also into signal objects (`sig~`, `osc~`, a `*~` inlet) | full | trace | trace |
| `change` `swap` | gating, also into `sig~`, `osc~` or a `*~` inlet | static | trace | trace |
| `clip` `mtof` `ftom` `dbtopow` `dbtorms` `powtodb` `rmstodb` | unit conversion, also into `sig~`, `osc~` or a `*~` inlet | static | trace | trace |
| `random` | random | subset | trace | trace |
| `table` | control table | subset | trace | trace |
| `tabread` `tabwrite` | table I/O | subset | trace | trace |
| `tabread4` | table read (4-point interpolation) | subset | pd only | pd only |
| `array` (`define` `size` `set` `sum` `get` `max` `min` `quantile` `random`) | table declaration, reads and writes | subset | pd only | pd only |
| `text` (`define` `d` `get` `size` `tolist` `search` `sequence` `set` `insert` `delete`) | text buffer | subset | pd only | pd only |
| `makefilename` | symbol formatting (finite inputs) | subset | pd only | pd only |
| `fudiformat` | a message as its FUDI text's bytes (static schedule, timed path) | subset | pd only | pd only |
| `fudiparse` | FUDI text bytes as messages (static schedule, timed path) | subset | pd only | pd only |
| `oscformat` | a list as an OSC message's bytes; `set`, `format` (static schedule, timed path) | subset | pd only | pd only |
| `oscparse` | OSC message / bundle bytes as address parts and values (static schedule, timed path) | subset | pd only | pd only |
| `soundfiler` | `soundfiler read` at load, by the host (`pdlang_host_load`) or embedded (`--embed-file`, `-fembed-files`) | subset | pd only | pd only |
| `tabhead` | table I/O | none | — | — |
| `makenote` `stripnote` | MIDI note helpers | subset | trace | trace |
| `poly` | MIDI voice allocator (hvcc mode: hvcc's libs/pd/poly.pd; libpd / pdlang mode: Pd's, at most 16 voices) | subset | trace | trace |
| `tgl` | toggle; a receive name with no in-patch sender is host input; `set`, `nonzero`, `send`, `receive`, `init`, `loadbang` | subset | trace | trace |
| `bng` | bang GUI; a receive name with no in-patch sender is host input; `flashtime`, `send`, `receive`, `init`, `loadbang` messages | subset | trace | trace |
| `floatatom` | number box; a receive name with no in-patch sender is host input | subset | trace | trace |
| `symbolatom` | symbol box (pd modes: Pd's methods, send / receive names); a receive name nothing sends to never fires | subset | trace | trace |
| `listbox` | list box (pd modes: Pd's methods and names); a receive name nothing sends to never fires; displays dropped | subset | pd only | pd only |
| `nbx` `hsl` `vsl` `hradio` `vradio` `knob` `popmenu` | GUI value; IEM GUI messages (desugar/iemmeth.rs), send == receive (pd) | subset | trace | trace |
| `vu` | VU meter | subset | pd only | pd only |
| `cnv` | canvas (no lets) | full | trace | trace |
| `toggle` `hslider` `vslider` `my_numbox` `my_canvas` `rdb` `radiobut` `radiobutton` `fswap` `page` | vanilla alias | subset | pd only | pd only |
| `hdl` `vdl` | old dial (list output); `send`, `receive`, `init`, `loadbang` messages | subset | pd only | pd only |
| `trace` | message pass-through with a count (Pd's tracing off) | subset | pd only | pd only |
| `savestate` | an abstraction's saved state, replayed as the parent file is read (the patch is never saved) | subset | pd only | pd only |
| `clone` | at load: `-s` `-x` `<n>` `all` `next` `this` `set`, bang-led, saved state; signal ports, sum order; no resize, -d | subset | pd only | pd only |
| `bang~` | bang per process() call | subset | trace | trace |
| `samplerate~` | sample rate query (a control object) | subset | pd only | pd only |
| `notein` `ctlin` `bendin` `pgmin` `touchin` `polytouchin` | MIDI input | subset | trace | trace |
| `midiin` `midirealtimein` | raw MIDI input | subset | trace | trace |
| `noteout` `ctlout` `bendout` `pgmout` `touchout` `polytouchout` | MIDI output | subset | trace | trace |
| `midiout` | raw MIDI output | subset | trace | trace |
| `expr` `if` | control expression | subset | trace | trace |

## hvcc behaviours

| Behaviour | Status |
|---|---|
| Signal fan-in summed in hvcc's order | PASS |
| Fused multiply-add where hvcc fuses (`fma_replacement`) | PASS |
| hvcc's reduce before `fma_replacement`: dead binops removed, an identity binop's connection re-routed, `snapshot~` kept | PASS |
| Signed zero at `dac~` (`y + 0.0f`) | PASS |
| Control fan-out in `#X connect` file order | PASS |
| `#X declare` / `#X f` records take no object ordinal | PASS |
| Escaped space kept in one atom | PASS |
| Empty object box ignored | PASS |
| Unknown object class refused, connected or not | PASS |
| User abstractions found in hvcc's search order (patch dir, `declare -path`) | PASS |
| `$0` / `$N` creation arguments substituted per instance | PASS |
| `#X coords` (graph-on-parent) in an abstraction or its sub-canvases ignored | PASS |
| A number object class (`$N` resolving to a float) is a float box, extra args dropped | PASS |
| Several loadbangs fire deeper first, then in instantiation order | PASS |
| `$0` / `$N` in `print` labels resolved | PASS |
| `#A` contents and table length as hvcc finalizes them | PASS |
| Table names public: one namespace across abstractions | PASS |
| GUI send / receive wired after every `#X connect` | PASS |
| GUI send / receive per sub-canvas and per abstraction instance | PASS |
| `tabread` clamps by its creation-argument table, also after `set` | PASS |
| `#X array` tables in root `graph` sub-canvases of a patch with a user abstraction | PASS |
| A canvas holding `#X array`, `#X coords` or closed by `graph` is a sub-graph at any depth | PASS |
| A read-only `tabread` on the run-time queue clamps and truncates the index as cTabread | PASS |
| Receive with no in-patch sender never fires on `pdlang_render`, with a warning | PASS |
| Receive with no in-patch sender is a host receiver on the ctx ABI (a bang, 1-4 floats) when exposed (`--host-receive`) | PASS |
| An unexposed receive with no in-patch sender never fires, with a warning (`unexposed-receive`) | PASS |
| Host message to an exposed receive that also has an in-patch sender is delivered | PASS |
| A receive the plan cannot make a host receiver: `pdlang_send` returns 0, with a compile-time warning | PASS |
| `list store` `send` delivered at the next block, stamped with the sending block | PASS |
| Symbol words after an `s` `r` `r~` `throw~` name dropped with an `extra-arguments` warning (libpd / pdlang) | PASS |
| Number words after an `s` `send` `r` `receive` name, no `@` word, dropped with an `extra-arguments` warning (libpd / pdlang) | PASS |
| Words after an `s` `r` name that hvcc ignores dropped with an `extra-arguments` warning (hvcc; a priority or `@` word stays refused) | PASS |
| Sub-patch `inlet~` carries a signal and messages (control half on outlet 1) | PASS |
| Signal lets ranked by x per canvas and flattened as pass-throughs (nested, fan-in, fan-out) | PASS |
| Sub-patch `inlet~` (libpd / pdlang): a float is its constant (also from inside), other messages leave outlet 1; empty `outlet~` 0 | PASS |
| Sub-patch `inlet~` (libpd / pdlang): a source that may send a float or another message while its right outlet is connected | refused |
| `outlet~` of a reblocked canvas below one tick (libpd / pdlang): adds into Pd's zeroed buffer, a -0 leaves as +0 | PASS |
| Delay lines inside a signal sub-patch run in hvcc's per-graph signal order (leaves in dict order, nested graphs) | PASS |
| `$0` delay-line names inside an abstraction: one line per instance | PASS |
| `snapshot~` reads the sample of its last message, output stamped one sample later | PASS |
| Several `snapshot~`s in one instant print in hvcc's signal (leaf post-order) order | PASS |
| `snapshot~` armed on the run-time queue by a host parameter: samples at the message, sends at ts + 1 | PASS |
| A run-time-queue `snapshot~` beside an `env~` (libpd / pdlang): the message loads its value, `env~`'s output a clock | PASS |
| An `env~` beside a message-driven `tabwrite~` / `tabplay~` (libpd / pdlang): on the run-time queue, its output in Pd's clock order | PASS |
| `env~` / `threshold~` clocks of one tick inside sub-patches (libpd / pdlang): in Pd's DSP order, nested `[pd]`s too | PASS |
| `until` (libpd / pdlang) as Pd's on the static schedule and the run-time queue: a count truncated (below 0: none), a bang until stopped | PASS |
| `until`, every mode: a counted loop that writes cells (counter, `random` seed, table) beside timed delays | PASS |
| A message loop re-entering a box before it has finished, every mode: a counter reset, a metro restart, a float into a running `until` | PASS |
| `until` in hvcc mode (hvcc's `until.pd`): a counted loop a host starts, on the run-time queue, beside a counter or a `delay` | PASS |
| A patch with no `dac~`, every mode: compiles silent with its prints and host sends, or reports its own located refusal | PASS |
| A bang into an `until` nothing in the patch stops (libpd / pdlang, queue): refused, as Pd would loop about 4 billion times | PASS |
| A run-time-queue counter re-seeded from `random` (libpd / pdlang): a `select` case or comparison its value cannot reach is not generated | PASS |
| A fed `tgl` on the run-time queue as libs/pd tgl.pd (`f 1` → `== 0` store) | PASS |
| A queued value into `phasor~`'s frequency updates the increment and keeps the phase | PASS |
| A run-time `lop~` / `hip~` cutoff recomputes the coefficients through lop~.pd / hip~.pd's f32 chain | PASS |
| A phase message into `osc~` (signal-rate or k-rate), constant or run-time, wrapped as HvSignalPhasor; phase 0 where its C is undefined | PASS |
| An unfed unnamed `tgl` on the run-time queue is inert (tgl.pd has no loadbang) | PASS |
| `vcf~` as libs/pd vcf~.pd: a `q` below 1e-05 passes the input through (L = x, R = 0) | PASS |
| A host-parameter `q` into `vcf~` on the run-time queue runs vcf~.pd's moses chain at its sample | PASS |
| `vd~` / `delread4~` ignore creation arguments after the delay-line name | PASS |
| A message into a plain `[inlet~]` of `samphold~` `vcf~` `vd~` `delread4~` (hvcc mode) is dropped; an unconnected one reads 0 | PASS |
| A user `[r __hv_<midi>]` with no MIDI input object receives the host's MIDI input | PASS |
| A `bang \; __hv_<midi> ...` remote send reaches the MIDI receivers on the run-time queue | PASS |
| MIDI input objects ignore creation arguments past the highest `$k` their abstraction reads | PASS |
| Host MIDI input drives `osc~` / `line~` / `lop~` / `phasor~` / `sig~` / a binop var through the host-parameter coupling | PASS |
| A MIDI output object beside a signal path sends to the host hook while the patch renders audio | PASS |
| hvcc mode: `midiout` passes any float list or bang to the host hook unconverted; its port goes to `__hv_midioutport` at init | PASS |
| hvcc mode: a symbol `ctlout` controller or MIDI output channel, extra `s~` / `r~` / `throw~` / `catch~` args as hvcc's abstractions | PASS |
| The pd modes: a symbol or 0 `ctlin` controller as Pd's `ctlin_list` (controller 0 only, its channel filter and outlets) | PASS |
| The pd modes: a symbol arg of a typed MIDI creator (`notein` .. `polytouchout`, `midiout`): Pd's bad arguments | refused |
| hvcc mode: `bang~` ignores its creation arguments as hvcc's libs/pd/bang~.pd does; a queue refusal of a `bang~` patch is the patch's error | PASS |
| The pd modes' MIDI outputs truncate and clamp each value as Pd (libpd's hooks); `midiout` sends each float atom with its port, skips symbol atoms | PASS |
| The pd modes' `midiout` posts Pd's errors: `no method for` an unknown selector, `inlet_wrong` for any non-float into its port (kept) | PASS |
| A user `[s __hv_<x>out @hv_param]` of a float list reaches the host hook whole (the hook reads its first floats) | PASS |
| Queue `snapshot~`s in nested sub-patches deliver in hvcc's per-graph order (control outlets are leaves) | PASS |
| A signal-fed `phasor~` frequency on the run-time queue | PASS |
| A `vcf~` `q` from any control route (loadbang, `delay`, `trigger`) on the run-time queue | PASS |
| A list into `lop~`'s cutoff stores element 1 as hz2rad's k; into `vcf~`'s q it is that message's threshold | PASS |
| An unconnected left inlet of `+~` `-~` `*~` `/~` `max~` `min~` reads a `var 0`; a symbol-led message into the var is ignored | PASS |
| A `*~` with k 0 and an unconnected right inlet is deleted (a `+0` into a `dac~` or a binop right inlet) | PASS |
| An `s~` fed only by `*~`s hvcc deletes reads +0 where each `r~` of its name feeds only `dac~` (or a `*~` into `dac~`) | PASS |
| A message to a table's name (`[s NAME]`, a `; NAME ...` box part) writes no table: hvcc's table has no receiver; `[r NAME]` gets it | PASS |
| An unconnected `hip~` / `lop~` signal inlet reads hvcc's zero buffer | PASS |
| A connection into an inlet a cyclone bitwise abstraction lacks is rejected | PASS |
| Several `dac~` objects add into the shared output buffers in hvcc's signal order | PASS |
| A `threshold~` bang made at a process() call's last sample is sent at the start of the next call | PASS |
| A message into `env~`'s plain `inlet~` is dropped; an `env~` with no input prints 0 every period | PASS |
| A user `[r __hv_init]` receives the loadbang bang | PASS |
| Init receivers ordered by an explicit int() priority argument, else `depth * 1000 - instance` | PASS |
| `symbol stop` into `delay` takes the `stop` case (hvcc's switchcase skips a leading `symbol`) | PASS |
| `s~` / `r~` / `throw~` / `catch~` in a signal sub-patch or read across graphs (the root among them) run in hvcc's per-graph order | PASS |
| A signal edge into `delread~`'s control inlet 0 is dropped (the creation-argument delay stays) | PASS |
| A control message into `delread~`'s delay-time inlet in hvcc mode (loadbang, host parameter, metro; hvcc's re-seek) | PASS |
| `poly`'s voice search in hvcc mode as a run-time queue loop whose body re-arms a delay or sets a `line~` (one-slot rule) | PASS |
| `t s` into `print` as `__cast_s` (bang → `bang`, float → `float`, a symbol message as is) | PASS |
| A symbol into `pack`'s left inlet stored as its hash (printed `0x%X`) | PASS |
| Cyclone bitwise ops truncate each operand to int; a message into their `inlet~` is dropped | PASS |
| Cyclone bitwise ops ignore creation arguments; an unconnected `inlet~` reads hvcc's zero buffer | PASS |
| Cyclone `asin~` `acos~` `acosh~` `atanh~` map NaN / ±inf to 0; the other trig ops pass ±inf through | PASS |
| A control-only inlet of a cyclone comparison becomes a `var` (pd2hv) | PASS |
| A comparison or `-~` `/~` `max~` `min~` with an argument and messages into its right inlet: an `fc` var initialised to the argument | PASS |
| The pd modes: `max~` / `min~` with messages and no signal on the right inlet take Pd's scalar order `l > k ? l : k` | PASS |
| Host message input queued at hvcc's timestamp, after the loadbang, in send order | PASS |
| MIDI input libs/pd quirks: channel filter, `pgmin` + 1, channel outlet `max 1` | PASS |
| Host output: an extern `@hv_param` send reaches the host hook, then in-patch receivers | PASS |
| Host parameters (`@hv_param` `@hv_event` `@raw` `@owl`): host-driven, no default sent at init, no clamping | PASS |
| A `pipe` whose delay follows a `metro` period from one run-time value, or fed through an exclusive spigot pair | PASS |
| A control-only vanilla signal binop inlet becomes a `var` (pd2hv; `fc` var = the arg), queued value applied before its sample | PASS |
| A queued value into `osc~`'s frequency updates the increment and keeps the phase | PASS |
| A phase into `phasor~`'s inlet 1 (constant or run-time) and its frequency from any queue route (`t`, `metro`, `del`, a receive) | PASS |
| A run-time phase (a float, or `ft1` into inlet 0) into a signal-frequency `phasor~` on the pd modes' queue (Pd's `phasor_ft1`) | PASS |
| `clip~` thresholds from control messages: hvcc's `min~` / `max~` pair in hvcc mode, a value cell per bound into Pd's `CLIP_DO` in the pd modes | PASS |
| A fed `lop~` / `hip~` / `bp~` / `biquad~` / `clip~` with a symbol argument: hvcc's never-fired chain's init coefficients, a symbol `clip~` bound 0 | PASS |
| Signal fan-in into `delwrite~` summed in hvcc's cascade order (also with a `delread~` feedback source) | PASS |
| Cascaded delay lines (a delay output into another line's writer) in hvcc's per-graph order | PASS |
| Root `s~` / `r~` / `throw~` / `catch~` beside delay lines: delay-line writes run before every `__varwrite~f` | PASS |
| A delay line inside a signal sub-patch beside `s~` / `r~` / `throw~` / `catch~` (hvcc mode): the per-graph order assumed, `unproven-signal-order` where they share a signal path | PASS |
| In-patch run-time control (`metro`, `del`) drives a signal binop var / `osc~` frequency without a host parameter | PASS |
| A queue-lowered `snapshot~` sets a message-driven `sig~` var (pd2hv); its signal inputs summed as fan-in | PASS |
| A control message into `lop~`'s signal inlet 0 through PdLibSignalGraph's `var 0` | PASS |
| libs/pd `line` with more creation arguments than it reads, on the run-time queue | PASS |
| Run-time control binops / unops as hvcc's C: integer `mod` `%` `div` on truncated operands, libm transcendentals | PASS |
| Audio input read per sample before the signal functions; input count = the highest `adc~` channel, a missing channel reads 0 | PASS |
| `random` on the run-time queue seeded with the `cRandom_init` seed hvcc baked into its build | PASS |
| `env~` as HvSignalEnvelope (HV_SIMD_NONE): hvcc's period default 512 clamped to the window, overlapping shift | PASS |
| `env~` output stamped at the process() start + 1, sent before the sample after its window ends | PASS |
| Run-time `line~` messages as HvSignalLine (a new ramp starts from x + m; a 0 ms ramp holds one sample) | PASS |
| A run-time `bp~` centre frequency recomputes the biquad coefficients through bp~.pd's f32 chain (hvcc mode) | PASS |
| Parameter descriptor = hvcc's metadata (attributes, `@owl` defaults, unconnected externs dropped) | PASS |
| MIDI output libs/pd quirks: channel − 1 clamped at 0, `bendout` + 8192, `pgmout` − 1 | PASS |
| Persistent-state ABI (`render-emit-ctx`) identical to `pdlang_render` | PASS |
| ARM hard-float ABI (AAPCS-VFP, FPv4-SP-D16) | links |
| `pow~` is an unguarded `powf`: NaN for a negative base to a fraction, inf for 0 to a negative power | PASS |
| `tabread~` `tabread4~` as libs/pd's graphs over hvcc's table: float clamp, truncation, `tabread4~` linear and fused | PASS |
| `tabread~` `tabread4~` in hvcc mode: a control float into the index is ignored as hvcc ignores it (reads point 0, a warning) | PASS |
| `tabread~` `tabread4~` in hvcc mode over a table only control `tabwrite` boxes write (a metro, a loadbang, a delay): its queue cells, as hvcc | PASS |
| `tabread~` `tabread4~` in hvcc mode over a table something else writes, a `set` into a reader, an `@hv_table` | refused |
| `tabwrite~` as libs/pd's graph: switchcase, a stoppable head, the `__delay` stop in hvcc's float ms, readers either side | PASS |
| `tabwrite~` `tabread~` `tabread4~` in hvcc mode inside a signal sub-patch: hvcc's per-graph order, the sub-graph at its place | PASS |
| `tabwrite~` `tabread~` `tabread4~` beside a delay line inside a signal sub-patch (hvcc mode): unwarned, the orders meeting only on signal paths | PASS |
| `tabwrite~` in hvcc mode: `set`, two writers, readers on both sides, control `tabread`, `@hv_table`, a delay-fed writer's reader into a delay line | refused |
| A control `tabwrite` / `tabread` of a table declared in another canvas (sub-patch, abstraction, top) in hvcc mode: one table by name, as hvcc | PASS |
| `tabosc4~` as libs/pd's graph: hvcc's phasor (message, signal or receive), phase × (n − 2), floor, linear and fused | PASS |
| `tabosc4~` `tabplay~` in hvcc mode over a table only control `tabwrite` boxes write (static-route-only too, `tabosc4~`): the queue's cells, as hvcc | PASS |
| `tabosc4~` in hvcc mode: `set`, an `array set` / `soundfiler` writer, < 2 points, a signal phase, a signal beside a message | refused |

## Vanilla Pd behaviours (`-fcompat=libpd` / `pdlang`)

| Behaviour | Status |
|---|---|
| `random` as Pd's: its generator, creation-order seeds, `seed` (a run-time value too), the range inlet, a float sets the range | PASS |
| `vd~` / `delread4~` as Pd's `sigvd_perform` on Pd's `c_n`-sample ring; a delay reader's DSP order vs its `delwrite~`, sub-patches too | PASS |
| Delay lines joined through a control path (`delread~` -> `snapshot~` / `env~` -> `sig~` -> `delwrite~`) in Pd's DSP sort (libpd / pdlang) | PASS |
| A delay reader no `delwrite~` writes outputs zeros, with a warning (`pvdn_*`, `hvsignal-test-vd`) | PASS |
| `vd~` / `delread4~` in `pdlang` mode: deviation `vd-float`, Pd's interpolation in binary32, >= 148.91 dB vs libpd | PASS |
| `metro` as Pd's: a missing or <= 0 period is 1 ms, exact ms, output before the re-arm (a period or `stop` from its own output applies at once) | PASS |
| `timer` as Pd's: the logical time of the triggering clock | PASS |
| `line~`'s right inlet as Pd's: the ramp time of the next float only, static and run-time | PASS |
| A right inlet's method by name into the left inlet: `ft1` into `delay` / `metro` / `line` (no float argument: Pd's post), `bang2` into `timer` | PASS |
| `makenote`'s `stop` (note-offs now, newest first) and `clear` (dropped) | PASS |
| `makenote`'s `stop` on the run-time queue: Pd's newest-first order with any notes pending, a `metro`-fed one bounded | PASS |
| A message box's `$0` is Pd's 0: `[$0 7(`, `[symbol $0-x(`, a `;` receiver `$0-r`, static and run-time; `$0-$1` run-time from a bounded argument | PASS |
| A message box's literal-`$` symbol (libpd / pdlang, `[symbol \\\$0-q(`): Pd's plain `$0-q`, its print, a `sel` case and a nameless `[s]`'s bus | PASS |
| Escapes as Pd's binbuf reads them (libpd / pdlang): a `makefilename` format with `\ ` beside `\;` / `\,`, a `[symbol x\\\,y]` argument | PASS |
| A message-box symbol with an escaped space, `;` or `,` (libpd / pdlang, `[symbol x\ y(`, `[symbol a\\\;b(`, `[symbol foo\;bar(`): one atom, no `;` send, in a `,`-sequenced box too, static, timed and run-time | PASS |
| An empty message box (libpd / pdlang): any message into it sends and posts nothing, static and run-time | PASS |
| A message box's `$k` past its incoming message (libpd / pdlang): Pd's out-of-range error post and 0, static and run-time | PASS |
| A bang into a message box with a `$k` (libpd / pdlang): no atoms, Pd's out-of-range post and 0, static, timed and run-time | PASS |
| A sub-patch's or abstraction's `inlet` / `outlet` objects at one x numbered as Pd's: the later one in the file first (hvcc: file order) | PASS |
| `vcf~` as Pd's `sigvcf_perform`: no centre clamp, Pd's cosine table, q clamped to [0, 1e19] by a message, the block-end state flush | PASS |
| `vcf~`'s qinv / ampcorrect (libpd and pdlang mode): computed only when q's bits change (a NaN q too), bit for bit with Pd's per-block values | PASS |
| `lop~` / `hip~` as Pd's `siglop_perf_scalar` / `sighip_perform`: Pd's coefficients, a cutoff from its block on, `hip~ 0` passes, the block-end flush | PASS |
| A signal inlet with no connection reads Pd's zeros (`lop~` `abs~` `cos~` `mtof~` `biquad~`, `vcf~`'s centre, a `delwrite~`, a sub-patch `inlet~`) | PASS |
| A wire into a MIDI input box (`notein` .. `polytouchin`) or from an outlet its channel arg removes is dropped, as Pd (libpd / pdlang) | PASS |
| A wire into a receive-named or out of a send-named `floatatom` / `symbolatom` / `listbox` is dropped, as Pd (libpd / pdlang) | PASS |
| An atom box's name fields as Pd reads them (libpd / pdlang): one leading `-` dropped, else `#` is `$`; `$0` / `$N` realised; hvcc mode verbatim | PASS |
| A fed `listbox` (libpd / pdlang): Pd's store / output (bang, float, symbol, list, empty list, `set`), send / receive names, static and run-time | PASS |
| A `listbox` with send == receive name, another selector into one; on the queue a run-time symbol or a second list shape with a symbol in it | refused |
| `bp~` as Pd's `sigbp`: fc / q defaults 0, Pd's coefficients at the DSP rate, a run-time fc or q (list: first float), the block-end flush | PASS |
| A float into a signal inlet of `vcf~` (0, 1), `samphold~` (0, 1), `bp~` (0) with no signal there is its Pd scalar, from 0 (p340) | PASS |
| `rpole~` `rzero~` `rzero_rev~` as Pd's: a creation arg is the coefficient while inlet 1 has no signal, `rpole~`'s block-end flush | PASS |
| `cpole~` `czero~` `czero_rev~` as Pd's kernels: their operation order, the creation args, `cpole~`'s block-end flush | PASS |
| Pd's filter methods: the raw filters' `set` / `clear`, `samphold~`'s `set` / `reset`, `bp~`'s `ft1` / `ft2`, `vcf~`'s `ft1` | PASS |
| `bp~`'s and `vcf~`'s `clear` (libpd / pdlang): the state 0 from the next block, static schedule and run-time queue | PASS |
| An `r~` / `catch~` that Pd's DSP order runs before its `s~` / `throw~` reads the previous block | PASS |
| An `r~` / `catch~` with no connected `s~` / `throw~` of its name reads zero, an `unsent-receive` warning at the box (hvcc mode: refused) | PASS |
| A load-time `set` re-targets `r~` / `throw~`; a float into `r~` / `catch~`, a `set` into `s~` / `catch~` posts Pd's no-method line (libpd / pdlang) | PASS |
| A signal edge into `r~` / `receive~` / `catch~` dropped with a `dropped-connection` warning, as Pd ignores it (libpd / pdlang) | PASS |
| An init `hsl` `vsl` `tgl` `nbx` `hradio` `vradio` starts at its saved value, sends its current value at load (cross-canvas order: open) | PASS |
| The IEM GUIs' editor methods (`color` `delta` `pos` `size` `label*` `orientation`) and `vu`'s: no output, as Pd's | PASS |
| A wired message box sends an IEM GUI a message Pd rejects (a symbol for a float, no method): Pd's error post, the GUI unchanged | PASS |
| A wired message box's `symbol`, `float <symbol>` or `list` part into an IEM GUI: Pd's post, or the message Pd turns it into | PASS |
| `biquad~` as Pd's `sigbiquad_list`: a missing creation-arg coefficient is 0 (hvcc mode keeps ff1's default 1) | PASS |
| `biquad~` creation args in the pd modes: a symbol coefficient is Pd's 0 (`atom_getfloatarg`); hvcc mode refuses one past `$1` / `$2` | PASS |
| `snapshot~` with creation args in the pd modes: Pd reads none, built as a plain `snapshot~` (hvcc mode refuses them) | PASS |
| `delay` / `metro` / `timer` float 0 time unit (Pd's empty unit) as 1 ms on the queue, `delay`'s on the static schedule too; Pd's post not made | PASS |
| `delay` / `metro` / `timer` creation tempo with no time unit or an unknown unit name as Pd's 1 ms, static and run-time; Pd's post not made | PASS |
| `delay` / `del` / `metro` / `timer` creation tempo with the unit name `ms` (Pd knows `msec`) as Pd's 1 ms, static and run-time; Pd's post not made | PASS |
| `mtof` as Pd's: 0 at <= -1500, clamped to 1499, `exp` in double, static and run-time | PASS |
| `ftom` as Pd's: -1500 at <= 0, `log` in double, static and run-time | PASS |
| `dbtopow` as Pd's: 0 at <= 0, clamped to 870, `exp` in double, static and run-time | PASS |
| `dbtorms` as Pd's: 0 at <= 0, clamped to 485, `exp` in double, static and run-time | PASS |
| `powtodb` as Pd's: 0 at <= 0, `log` in double, a negative result is 0, static and run-time | PASS |
| `rmstodb` as Pd's: 0 at <= 0, `log` in double, a negative result is 0, static and run-time | PASS |
| `mtof~` `ftom~` `dbtopow~` `dbtorms~` `powtodb~` `rmstodb~` as Pd's: the control objects' clamps and branches, `exp` / `log` in double, rounded once | PASS |
| `log~` as Pd's: -1000 at <= 0, `log` in double, a float multiplier for a scalar base, `logf` for a signal base of 1 or <= 0 | PASS |
| `log~` with a scalar left operand (a float or nothing) as Pd's reverse scalar (-1000 at base <= 1 or value < 0) and two-scalar forms | PASS |
| A list into the main inlet of a signal binop, `dac~`, `log~`, oscillator, filter, `fft~` or `tabread4~`, spread as Pd's `obj_list` (pd modes) | PASS |
| A list into the main inlet of `expr~`, `fexpr~`, `swap`, `int`, `moses` or `metro`, a bang beside it included, as Pd's `obj_list` (pd modes) | PASS |
| A list into the main inlet of a cyclone comparison (`>~` ...), spread over its two inlets (pd modes) | PASS |
| A list the host sends into any of those main inlets, spread as Pd's `obj_list`, in a `block~` region too (pd modes) | PASS |
| That host list into `lop~` beside a `clear`, `fexpr~` beside a method (warned), or at `--host-atoms=float`: its first float alone (pd modes) | FAIL |
| A word, symbol, list or bang a control box's inlet has no method for: Pd's console line and nothing else (pd modes) | PASS |
| That word made in the patch: out of `list trim`, `route`, `$1`, `symbol`, `makefilename`, a text's line; a list led by a symbol (pd modes) | PASS |
| That word out of `list trim` after `pack s`, `list prepend`'s right inlet or a text the patch writes (pd modes) | refused |
| A name made at run time that is a control box's method, `tempo` say: posted as no method, not run (pd modes) | FAIL trace |
| A selector with a `$1` inside its name (`x$1 3`, `st$1`) into a control box, as the name Pd builds (pd modes) | PASS |
| That selector from a message without the atom (a bang, so a host receive straight into the box) (pd modes) | refused |
| A word made in the patch into a signal binop, oscillator or filter: Pd's console line and nothing else (pd modes) | PASS |
| `metro`'s `tempo`, or a method of `fexpr~`, beside a list from one source (pd modes) | refused |
| A list into `threshold~`'s main inlet; one source's `clear` and list into `lop~`, `set` and list into `slop~` or `tabread4~` (pd modes) | refused |
| A one-float list (`[list 0.5(`, `[t l]`, `[list append]`) into any inlet of a signal object is that float, static, timed and queue (libpd / pdlang) | PASS |
| `pow~` as Pd's: 0 to a negative power and a negative base to a non-integer power are 0; `pow` in double, rounded once | PASS |
| `slop~` as Pd's: clamped increments and limits, both slews, the block-end state flush; `set` lowered; a `log~` / `slop~` fan-in sums in DSP order | PASS |
| `lop~` with a signal cutoff as Pd's: a clamped coefficient per sample, a float beside the signal ignored, the block-end flush; hvcc refuses | PASS |
| `fft~` `ifft~` as Pd's: unnormalised radix-2 over the 64-point tick, binary64 in libpd mode, binary32 in pdlang mode (`fft-float`) | PASS |
| `rfft~` `rifft~` as Pd's: the packed half spectrum (zeros above bin 32), `rifft~` unnormalised, binary64 in libpd mode, binary32 in pdlang mode | PASS |
| `framp~` as Pd's: bins 1-30 by the neighbour formula, `pow > 1e-19`, zeros elsewhere, binary32 and a square root in every mode | PASS |
| `lrshift~` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `bob~` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `loop~` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `sigmund~` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `fiddle~` `fiddle` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `bonk~` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `pique` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `pique` with a table name only the running patch knows (a `$1`, a run-time list) or a table written by more than one `tabwrite~` | refused |
| `atodb~` `dbtoa~` `delta~` `phasewrap~` `trunc~` in hvcc mode (an unknown class there; libpd / pdlang mode run the cyclone C through the runtime) | refused |
| `maximum~` `minimum~` `rdiv~` `rminus~` `modulo~` `Pow~` `downsamp~` `Clip~` `thresh~` `degrade~` `zerox~` in hvcc mode (an unknown class there) | refused |
| `avg~` in hvcc mode (an unknown class there; libpd / pdlang mode run the cyclone C through the externals runtime) | refused |
| `peakamp~` in hvcc mode (an unknown class there; libpd / pdlang mode run the cyclone C through the externals runtime) | refused |
| `onepole~` `lores~` `reson~` `phaseshift~` `deltaclip~` `round~` `cross~` `triangle~` in hvcc mode (an unknown class there) | refused |
| `svf~` `scale~` `trapezoid~` in hvcc mode (an unknown class there; libpd / pdlang mode run the cyclone C through the externals runtime) | refused |
| `change~` `overdrive~` `mstosamps~` `sampstoms~` in hvcc mode (an unknown class there; libpd / pdlang mode run the cyclone C through the runtime) | refused |
| A float or other message into the main inlet of `change~` `overdrive~` `mstosamps~` `sampstoms~` (a float method, not lowered yet) | refused |
| An edge out of the control outlet of `mstosamps~` or `sampstoms~` (only their float method sends from it, not lowered yet) | refused |
| A float on a second or third signal inlet of a lowered C external (`bob~` `maximum~` ...) is a constant signal; any other message is refused | PASS |
| A method message into a C external unit's main inlet is a queue call: `bob~` `loop~` `zerox~` `onepole~` `triangle~`, exact + trace vs libpd | PASS |
| A message a C external has no method for (`clear` into `lrshift~`, a bang into `delta~`) posts Pd's `no method` line, line-exact vs libpd | PASS |
| A float into the main inlet of a C external with a `signal` method (`trunc~` `avg~`) posts Pd's `no method for 'float'`; a list method takes it | PASS |
| A symbol-argument method (`set foo`) or a float beside a method in one message box into a C external unit | refused |
| A C external's symbol creation atoms (libpd / pdlang: `white~ -seed 1`, `rescale -exp 4`, `rand.hist -u 1 1`) reach its constructor as Pd's | PASS |
| A C external's symbol creation atom at or before one a descriptor rule reads as a float; a multiout flag (`white~ -ch 2`) | refused |
| A C external's creation flag that sizes its heap (`rand.hist -size 1000 -eq 1`, `ffdelay~ -size`): the descriptor's `flags` rule counted | PASS |
| A C external's heap with no creation atom above 48 kHz (`comb.rev~`, `fbdelay~` up to `--max-sample-rate`): the descriptor's `heap_sr` rule counted | PASS |
| A heap of a power of two of a flag's float beside another flag's line (ELSE's `fdn.rev~ -size 16..20 -max m`): the `heap_pow2` rule | PASS |
| ELSE's `fdn.rev~` bare or `-size 21` (past the 8 MiB heap its rule was measured in), or with `-exp` (its constructor never returns) | refused |
| A creation flag that changes a C external's lets or messages (`rand.f -n 3`), or a heap flag with no float after it | refused |
| A creation argument a class gives a signal inlet as its scalar (`maximum~ 5`) is that inlet's constant signal until a signal or float arrives | PASS |
| `bob~` vs the runtime-hosted C: 3 signal inlets, floats and sweeps, series, after `lrshift~` (evidence is the C, not libpd) | inf dB |
| `atodb~` `dbtoa~` `delta~` `phasewrap~` `trunc~` vs the runtime-hosted C: ramps, `osc~`, noise, floats, clamps, series (evidence: the C, not libpd) | inf dB |
| The ten third-batch cyclone classes vs the runtime-hosted C: arguments, defaults, signal or float over an argument, series (21 rows; not libpd) | inf dB |
| The eight fourth-batch cyclone classes vs the runtime-hosted C: arguments, defaults, signal or float over an argument, series (41 rows; not libpd) | inf dB |
| `lrshift~` as Pd's own C through the runtime: 12 rows exact vs libpd with the real C, traces line-exact, both pd modes (`tests/cases/externals.mk`) | PASS |
| `bob~` as Pd's own C through the runtime: 13 rows exact vs libpd with the real C, traces line-exact, both pd modes (`tests/cases/externals.mk`) | PASS |
| `loop~` as Pd's own C through the runtime: 12 rows exact vs libpd with the real C, traces line-exact, both pd modes (`tests/cases/extpath.mk`) | PASS |
| `sigmund~` as Pd's own C over Pd's FFT through the runtime: 8 rows exact vs libpd, traces line-exact, both pd modes; an analysis of 4096 points or more refused on thumbv7em, its stack buffer (`tests/cases/extfft.mk`) | PASS |
| `fiddle~` as Pd's own C over Pd's FFT through the runtime: 11 rows exact vs libpd (a loadbang `npoints` direct and via `[delay 0]`), traces line-exact, both pd modes; sizes outside 128..8192 and thumbv7em refused (`tests/cases/extfft.mk`) | PASS |
| `bonk~` as Pd's own C through the runtime: 21 rows exact vs libpd, 20 traces line-exact, both pd modes (`tests/cases/extbonk.mk`) | PASS |
| `pique` as Pd's own C through the runtime, its `list` naming two saved tables: 6 rows exact vs libpd, traces line-exact, both pd modes | PASS |
| `pique` on tables a `tabwrite~` fills: 8 rows exact and line-exact in libpd mode; pdlang mode's 1 audio 141.73 dB, 6 traces to 1e-5 (`fft-float`) | PASS |
| A class from an `--ext-path` descriptor (`byogain~`): 5 rows exact vs libpd with its C linked, a method call, traces line-exact, both pd modes | PASS |
| `zerox~` as cyclone's own C: 21 rows inf dB vs libpd running the real C, both outlets, a first-sample hit, volumes, both pd modes (`cyclone-ext`) | PASS |
| `avg~` as cyclone's own C, a sink unit called by a `bang`: 16 rows inf dB vs libpd, bang timing, outlet order, beside `choice`, both pd modes | PASS |
| `choice` as Pd's own C on the queue: 15 rows inf dB vs libpd, add / list / clear / print / `choice 1`, outlet order, `[delay]`, both pd modes | PASS |
| `lrshift~`, `choice` and `avg~` in one patch: one instance numbering for the unit, the queue call and the init | PASS |
| `peakamp~` as cyclone's own C, the first clock: 18 rows inf dB vs libpd, waits 0 to 100, `ft1`, host `ft1` / bang at a clock tick, both pd modes | PASS |
| A clock a C external sets in `perform` fires at the next tick start, before that tick's DSP, as one queue node per clock (`peakamp~`) | PASS |
| A message a C external sends from `perform` (libpd / pdlang): run at the tick end through its perform target, in order, into control boxes, a print or a delay (ELSE's `adsr~` `asr~` `xgate~`, `else-ext`) | PASS |
| A message a C external sends from `perform` that reaches a signal object, a table, another external or a `;` message box | refused |
| A C external's clock that sends beside a signal outlet, its main inlet's float a call (ELSE's `ramp~` `envgen~`, `else-ext`) | PASS |
| ELSE's `envgen~` with a sustain point (`-suspoint`, a `suspoint` message): each attack leaks a heap block (`leaks`) | refused |
| ELSE's `xmod~` beside a class whose setup makes the sine table it reads (`fm~`, `sine~`, ...; `needs`, `else-ext`) | PASS |
| ELSE's `xmod~` in a patch with no box of a class that makes its sine table (the descriptor's `needs` line) | refused |
| A C external call the heap dropped and could not undo leaves the instance inert, with one post, never a crash | PASS |
| `choice` heap cap (`heap_ctor` + `heap_msg`): the add past 372 templates is dropped with one post, the rest kept (`ext-heap-cap`) | PASS |
| A C external's `malloc` / `calloc` / `realloc` / `free` on the instance's own heap (a block of its own from 1 KiB); freeing a block malloc did not make posts, abandoned | PASS |
| A C external linking a library's shared source; a table its setup caches in a static, kept across patch starts; a native heap past 64 KB | PASS |
| An inlet scalar from a C external's last float creation argument, wherever it is (`arglast`: ELSE's `glide~` `smooth~` `drive~` `power~`) | PASS |
| An inlet scalar only a C external's constructor knows (`ctor`), the externals runtime's at an unconnected inlet (ELSE's `rand.f~` `xfade~`) | PASS |
| A float into such a `ctor` signal inlet of a C external (libpd / pdlang): Pd's scalar write, read from the next `perform` | PASS |
| A C external's unconnected main signal inlet reads its `CLASS_MAINSIGNALIN` field the constructor set (ELSE's `xmod~` `fm~` `pm~`) | PASS |
| A C external that asks for its signal connections (ELSE's magic: `sine~` `saw~` `lowpass~`) through the externals runtime's `m_imp.h` / `g_canvas.h` | PASS |
| ELSE's `pluck~` (libpd / pdlang): an audio trigger, a float or list trigger, `midi`, `clear`, exact + trace vs libpd | PASS |
| ELSE's `pluck~` with `-in` | refused |
| A C external's output vector re-inhabits its own freed input's, as Pd's `ugen_doit` hands them out (ELSE's `mix~` `rotate.mc~` `xselect2.mc~`) | PASS |
| A C external's output made multichannel by a creation or method atom's value (ELSE's `white~` `ch 2`, `group~ 2`, `repeat~ 4`) | refused |
| A C external's lets set by a creation value or argument count to others, in no row (ELSE's `spread~ 3 2` `select~ 9` `limit 100 1` `match~` of six values) | refused |
| A C external's argument count in a measured `variadic table` row: the row's lets (ELSE's `chance~ 50 50` `match~ 1 2 3` `chance 1 2` `routeall a b` `pack2 5`), exact + trace vs libpd | PASS |
| A C external's creation value its constructor clips or truncates to its descriptor's lets (ELSE's `xfade~ 0` `xfade~ 1.5` `rotate~ -1`) | PASS |
| A C external's creation value in a measured `letshapes` row: the row's lets (ELSE's `shift 2` `unmerge 3` `xfade~ 2.5` `select~ 7`) | PASS |
| A list or float into a C external of a `listsends` entry (ELSE's `unmerge` `sort` `quantizer` `op` `slice`): an arm per outlet and length (pd modes) | PASS |
| That list into `unmerge` or `slice` with its group-size or count inlet connected, or past the outlet hook's 64 floats | refused |
| A C external's messages under selectors of its own C, of an `outshapes` entry (ELSE's `float2bits`: `list` of 32 bits; `mantissa`, `exponent`, `sign` after `split`): an arm per shape matching its selector, through `pdlang_ext_call_a` (pd modes) | PASS |
| ELSE's `factor` (float or list of 1 to 24) and `listspread` (bang / float per outlet, each `letshapes` row's own): shape arms (pd modes) | PASS |
| A constant name in a list into ELSE's `delace`, `unmerge`, `slice` or `listspread`: it leaves from the outlet that sends its atom (pd modes) | PASS |
| A message into ELSE's `routeall` with up to five creation arguments (floats or names), constant names in it: sent on whole from the outlet its C picks (pd modes) | PASS |
| `routeall` with six or more creation arguments, or a name made at run time into any of the five | refused |
| A word a C external has no method for, with constant names after it: Pd's `no method for` post (pd modes) | PASS |
| ELSE's `symbol2any` of a plain constant name: the name sent on as its selector (`outshapes` `(s)`), found in the sorted symbol index (pd modes) | PASS |
| A message a C external keeps and sends later (`stored`: ELSE's `hot`, `limit`): an arm per message the box can get (pd modes) | PASS |
| A message into such a box whose name is made from a number (`tone$1`), or more than 64 distinct messages into one inlet | refused |
| A message a C external sends on whole from any outlet (`echoparts ... whole`: ELSE's `robin`, `router`, `changed`; pd modes) | PASS |
| A bang into ELSE's `changed` (`stored bang`): the last message either inlet kept (pd modes) | PASS |
| A shape with a symbol atom or a name made at run time (`s` / `c` / `n` / `(n)`), an echo of a non-plain name, or from a clock or perform | refused |
| A C external's inlet or outlet on another object than the one its constructor returns (ELSE's `op` `pack2` `selector`) | refused |
| A message into a C external other than a bang, floats or a float method, or a feedback path to the same instance, is refused by name | refused |
| A C external's `c:bang` outlet on the queue (libpd / pdlang): a bang downstream (ELSE's `chance` `tempo`), exact + trace vs libpd | PASS |
| A C external's outlet storing a cell beside a send named at load by `makefilename`: the name folds (libpd / pdlang; ELSE `pel_mf_*`) | PASS |
| A box `<lib>/<class>` (`else/order`, `else/ceil~`) is the class of that library's `--ext-path` descriptor (libpd / pdlang) | PASS |
| Two compiles of one process (a library user, a test binary) each see only their own `--ext-path` descriptors (libpd / pdlang) | PASS |
| A C external's `loadbang` method (ELSE's `lb` `loadbanger`) called at load in Pd's order among the `[loadbang]`s (libpd / pdlang) | PASS |
| ELSE's `lb` / `loadbanger` with N outlets, `-init`, `-fin` (libpd / pdlang): lowered to vanilla boxes, exact + trace vs libpd | PASS |
| ELSE's `lb -init` inside an abstraction whose bang reaches a box or receiver outside the instance (a store into a cold inlet inside it lowers) | refused |
| ELSE's `var` (names, bang, list, float) and `canvas.edit` (load, bang) (libpd / pdlang): lowered to vanilla boxes, exact + trace | PASS |
| ELSE's `var` fed a symbol or another selector, `canvas.edit` fed anything but a bang | refused |
| Ctxs of patches with C externals (each its own `--symbol-prefix`), or one patch twice, in one process: each renders as alone | PASS |
| ELSE's `initmess`, `sr~` (`-khz` `-ms` `-sec`), `nyquist~` (libpd / pdlang): lowered to vanilla boxes at load, exact + trace vs libpd | PASS |
| ELSE's `sr~` / `nyquist~` fed more than a bang, with a `[value]` name or in a resampled canvas; an unresolved `$` in `initmess` | refused |
| ELSE's `message` (bang-fed, right inlet free) and `click` (dropped, never fires) (libpd / pdlang): exact + trace vs libpd | PASS |
| ELSE's `message` fed more than a bang or into its right inlet; `click` with a send to a `pd-` canvas name | refused |
| A wire from past a C external's outlets: dropped with `-Wdropped-connection`, as Pd fails it (libpd / pdlang) | PASS |
| ELSE's `args` banged at load (libpd / pdlang): its instance's or an owner's arguments, its `-` break mode, lowered by pdlang's loader | PASS |
| ELSE's `args` fed anything but a bang (a list, `set-args`), which replaces the arguments it sends | refused |
| ELSE's `default` (libpd / pdlang): its stored message on a bang, every other message passed through, lowered by pdlang's loader | PASS |
| ELSE's `default` with its right inlet connected, which replaces the message it sends | refused |
| ELSE's `receiver` / `sender` with creation names (depth, `-local`, one or two names) (libpd / pdlang): lowered to vanilla r / s boxes, exact + trace | PASS |
| ELSE's `receiver` set once at load by one constant `symbol` (libpd / pdlang; one or two names, `-local`): bound at load, exact + trace | PASS |
| ELSE's `receiver` re-bound by `symbol`s or lists of 1-2 names, `clear`, `bang`, a bounded name set (libpd / pdlang): head of the bus, exact + trace | PASS |
| ELSE's `receiver`s re-bound onto one name, at load or while the patch runs, up to 8 linked name slots (libpd / pdlang): newest bind first, exact + trace | PASS |
| ELSE's `receiver` learn mode (`learn`, `deactivate`, `forget`), one learner per patch, `sender`'s ping (libpd / pdlang): exact + trace | PASS |
| ELSE's `receiver` learn mode: two or more learners, a learner beside an ELSE `knob`, a learn or a ping during a ping, a re-learn | refused |
| ELSE's `receiver` fed a list ELSE posts for, an open name set, more than 8 slots on shared names, a name a nameless `[v]` takes at load; `sender` with a box wired into a name inlet | refused |
| ELSE's `dollsym` (libpd / pdlang): creation symbol, `symbol`, a no-argument anything, `bang`, a constant or a finite run-time set, exact + trace | PASS |
| ELSE's `dollsym` fed a run-time symbol from an open set, or a symbol that is not one plain symbol once realised | refused |
| ELSE's `format` (libpd / pdlang, queue): a constant, finite run-time symbols or bounded floats into `%s` / `%d`, two slots, instances | PASS |
| ELSE's `format`: an open input set, a run-time float into `%f` / `%g` / `%s`, a symbol into a number slot, `%c` / `%a`; hvcc mode | refused |
| ELSE's `canvas.setname` (libpd / pdlang): its name a canvas's; `vis` `dirty` `goprect` `donecanvasdialog` sent there dropped with a warning | PASS |
| `-Wdollar-zero-value` as Pd reads `$0` (libpd / pdlang): none for `canvas.setname $0-x`, one for a bare `$0` abstraction argument or value argument (`[f $0]`, as the escaped `\$0`) | PASS |
| ELSE's `canvas.setname` with a box wired in, or any other message sent to its name (`obj` `connect` `clear` ...) | refused |
| The C externals runtime linked into a native / wasm32 / thumbv7em patch object, a COMDAT per definition by ABI; two ABIs fail the link | PASS |
| A host links a patch with C externals plus its class libraries, no runtime library; `-fextrt=external` objects also link `libpdlang_extrt.a` | PASS |
| A connected C external outlet that sends neither a float, a bang nor a list of floats (`c:anything`, `c:symbol`) | refused |
| `choice` in hvcc mode (hvcc has no such object; libpd / pdlang mode run its own C through the externals runtime) | refused |
| `acos` `asin` `acosh` `asinh` `atanh` `cosh` `sinh` `rdiv` `rminus` as cyclone's own C: 101 rows inf dB vs libpd, traces line-exact, both pd modes (`cyclone-ext`) | PASS |
| `mean` `accum` `peak` `trough` as cyclone's own C: 62 rows inf dB vs libpd, traces line-exact, both pd modes (`cyclone-ext`) | PASS |
| `poltocar` `cartopol` `split` as cyclone's own C: 44 rows inf dB vs libpd, traces line-exact, both pd modes (`cyclone-ext`) | PASS |
| `maximum` `minimum` as cyclone's own C: 38 rows inf dB vs libpd, lists of up to 256 floats, traces line-exact, both pd modes | PASS |
| `linedrive` as cyclone's own C: 24 rows inf dB vs libpd, its list of 2 floats into print, unpack, pack, +, route, line, t | PASS |
| `scale` as cyclone's own C: 33 rows inf dB vs libpd, exponents, ranges, a bang, NaN, `classic`, its list of 1 into print, unpack, pack, + | PASS |
| A float or a list of one into a `floatinlet_new` inlet (`rdiv` `rminus` `poltocar` `cartopol` `split`) writes the object: 64 rows inf dB vs libpd | PASS |
| The nine cyclone control classes in hvcc mode (an unknown object there); a symbol into one of them | refused |
| `mean` `accum` `peak` `trough` in hvcc mode (an unknown object there); a list of two floats into `accum` | refused |
| `poltocar` `cartopol` `split` in hvcc mode (an unknown object there); a list of two floats into their main inlet | refused |
| `maximum` `minimum` in hvcc mode (an unknown object there); a message of more than 256 floats in the pd modes | refused |
| `linedrive` in hvcc mode (an unknown object there); a list of two floats into its main inlet in the pd modes | refused |
| `scale` in hvcc mode (an unknown object there); in the pd modes a list of two floats, a symbol, `@classic` | refused |
| A patch with more than 128 C external instances, 32 classes, or 256 inlets or outlets the externals runtime makes is refused at build time by name | refused |
| The twenty-one control classes in one runtime-hosted probe within the externals runtime's tables (`cyclone-ext`, `p262_zzz_control_classes`) | PASS |
| `atodb~` as cyclone's own C through the runtime: 2 rows inf dB vs libpd running the real C, negative samples a NaN, both pd modes (`cyclone-ext`) | PASS |
| `dbtoa~` as cyclone's own C through the runtime: 2 rows inf dB vs libpd running the C, -60..60 dB, a `sig~` constant, both pd modes (`cyclone-ext`) | PASS |
| `delta~` as cyclone's own C through the runtime: 3 rows inf dB vs libpd running the real C, wrap, noise, block edges, both pd modes (`cyclone-ext`) | PASS |
| `phasewrap~` as cyclone's own C through the runtime: 3 rows inf dB vs libpd running the real C, +-7 and +-1e6, both pd modes (`cyclone-ext`) | PASS |
| `trunc~` as cyclone's own C through the runtime: 2 rows inf dB vs libpd running the C, with and without an argument, both pd modes (`cyclone-ext`) | PASS |
| `maximum~` as cyclone's own C: 6 rows inf dB vs libpd running the real C, argument, signals, a float over it, both pd modes (`cyclone-ext`) | PASS |
| `minimum~` as cyclone's own C: 3 rows inf dB vs libpd running the real C, argument, noise, a signal in inlet 1, both pd modes (`cyclone-ext`) | PASS |
| `rdiv~` as cyclone's own C: 4 rows inf dB vs libpd running the real C, divisor 0, no argument, both pd modes (`cyclone-ext`) | PASS |
| `rminus~` as cyclone's own C: 2 rows inf dB vs libpd running the real C, an argument, a float over it, both pd modes (`cyclone-ext`) | PASS |
| `modulo~` as cyclone's own C: 4 rows inf dB vs libpd running the real C, modulus 0, a signal modulus, both pd modes (`cyclone-ext`) | PASS |
| `Pow~` as cyclone's own C: 4 rows inf dB vs libpd running the real C, a negative base, a signal base, both pd modes (`cyclone-ext`) | PASS |
| `downsamp~` as cyclone's own C: 5 rows inf dB vs libpd running the real C, counts 0, 4, 1000, a signal count, both pd modes (`cyclone-ext`) | PASS |
| `Clip~` as cyclone's own C: 7 rows inf dB vs libpd running the real C, reversed bounds, signals, host floats, both pd modes (`cyclone-ext`) | PASS |
| `thresh~` as cyclone's own C: 5 rows inf dB vs libpd running the real C, hysteresis, noise, a host source, both pd modes (`cyclone-ext`) | PASS |
| `degrade~` as cyclone's own C: 9 rows inf dB vs libpd running the real C, 1 and 32 bits, a rate past 1, signals, both pd modes (`cyclone-ext`) | PASS |
| The eight fourth-batch cyclone classes as cyclone's own C: 54 rows inf dB vs libpd running the real C, traces line-exact, both pd modes | PASS |
| `bang~` as Pd's: a bang at each tick start after the first, in DSP order among `env~` / `threshold~` clocks, after a host message | PASS |
| `bang~` beside a `; pd dsp 1` (a no-op while DSP runs) | PASS |
| `bang~` beside a block unit; in a `block~` region (also in a plain sub-patch of it): once per run, at the next tick start, in DSP order | PASS |
| `bang~` in a `switch~` canvas, a region of hop below one tick, or beside another message to `pd` (`; pd dsp 0`); a connection into it | refused |
| The per-sample maths, Pd's 13 filters, `tabreceive~` `tabread~` `tabread4~` in a `switch~` canvas (libpd / pdlang): frozen while off | PASS |
| `tabsend~` `s~` `throw~` `r~` in a `switch~` sub-patch (libpd / pdlang): off, a writer's last block held, no throw, a reader's zeros | PASS |
| `print~` `tabosc4~` `tabwrite~` `catch~` in a `switch~` sub-patch (libpd / pdlang): held while off, `catch~`'s bus piling up as Pd's | PASS |
| `line~` in a `switch~` sub-patch (libpd / pdlang): its ramp frozen while off, a target sent while off ramps from the first tick on | PASS |
| `catch~` fed by a `throw~` of its own `switch~` canvas (libpd / pdlang): the throw adds only while on, in Pd's DSP order | PASS |
| `vline~` in a `switch~` sub-patch (libpd / pdlang): its value frozen while off, a segment still ends at its scheduled time | PASS |
| `delwrite~` with its `delread~`s in one `switch~` sub-patch, a `delread~` there of a root line (libpd / pdlang): held while off | PASS |
| `snapshot~` `env~` `threshold~` in a `switch~` sub-patch (libpd / pdlang): frozen while off, `snapshot~`'s bang answered, on the queue | PASS |
| A message into `osc~` `phasor~` `tabosc4~` `noise~` in a `switch~` canvas (libpd / pdlang): set at once, the phase held while off (`swm_*`) | PASS |
| `vd~` `delread4~`, a delay line read outside its `switch~` canvas, a root-canvas writer or receive in one | refused |
| A `switch~` sub-patch inside others, any depth (libpd / pdlang): it runs only while every switch around it is on (`swn_*` rows) | PASS |
| `tabsend~` `s~` `throw~` `r~` `catch~` `print~` `snapshot~` `env~` `threshold~` in a nested `switch~` sub-patch (libpd / pdlang, `swk_*`) | PASS |
| A C external in a nested `switch~` canvas; a reblocking nest; a `catch~` and a `throw~` of two switched canvases | refused |
| A C external's signal box in a `switch~` sub-patch (libpd / pdlang): its perform skipped and its inputs frozen while off (`cyclone-ext`) | PASS |
| A `pipe` float-slot outlet into the `switch~` of a stateful canvas (libpd / pdlang): ELSE's `[0( -> [pipe 50]` switch-off (`swx_*`) | PASS |
| A C external in a root-canvas `switch~`; a node feeding both a switched external's inputs and another exit; a `pipe` symbol slot into one | refused |
| `vsnapshot~` as Pd's: the previous tick's block at the message's own time; a host bang at its own sample in pdlang mode (`tests`) | PASS |
| `vsnapshot~` in hvcc mode, beside a block unit, in a `block~` / `switch~` canvas, or beside `; pd dsp`; a symbol into it | refused |
| `vline~` as Pd's: float, list, `stop`, the right inlets, delays at sub-sample times, Pd's insertion rules (`pvl_*` rows) | PASS |
| `vline~` in `pdlang` mode: deviation `vline-time`, segment starts at the sample clock's message times, >= 148.40 dB | PASS |
| `vline~` past its segment cap: the new segment dropped, one post (deviation `vline-cap`) | PASS |
| `vline~` in hvcc mode, in a `block~` or reblocking `switch~` canvas, with a signal into it | refused |
| `print~` as Pd's: `label:` and 8 rows of `%.4g` at the tick end, count by bang or float, Pd's DSP order, a host hook (`tests`) | PASS |
| `print~` in hvcc mode, beside a block unit, in a `block~` / `switch~` canvas, or beside `; pd dsp`; a symbol, a label over 64 bytes or with a `$` | refused |
| `framp~` frequency outlet over an `rfft~` in pdlang mode (a patch with `framp~` keeps binary64 transforms; a 777 Hz sine, a sweep): inf dB | PASS |
| A float on a signal inlet of `fft~` `ifft~` `rfft~` `rifft~` `framp~` is a constant signal (libpd / pdlang) | PASS |
| `pipe` / `delay` pending messages: libpd / pdlang size the pool to a proven bound (<= 64) with Pd's ms periods | PASS |
| `pipe <symbol>` (libpd / pdlang): Pd's one-float pipe of delay 0 on the queue and the static schedule, without its `bad time delay value` post | PASS |
| A `pipe` no rule bounds (`env~`- or host-fed), libpd / pdlang: a pool of 64, a full one drops and posts once (`delay-pool-cap`) | PASS |
| A `pipe`'s `flush` on the run-time queue (libpd / pdlang): Pd's newest-first order, any pending count; a `metro`- or `del`-fed flushed pipe bounded | PASS |
| A flushed `pipe` / stopped `makenote` fed by finite `del`s and one `metro` or self-rearming `del` (libpd / pdlang): bound <= 8 | PASS |
| A flushed `pipe` whose output re-enters it during the flush, two periodic feeders, or a feed bound over 8 (libpd / pdlang) | refused |
| `delwrite~` `delread~` `delread4~` `vd~` with a `$0` name in the root file (libpd / pdlang) | PASS |
| A nonzero number as a `table` / `delwrite~` / `delread~` / `vd~` / `delread4~` name (libpd / pdlang): Pd's bad arguments | refused |
| `delwrite~ 0` as Pd's line named `delwrite~` (libpd / pdlang); a reader named 0 (Pd: zeros) | PASS |
| A `delwrite~` with no, 0 or negative delay time is Pd's one-sample line (libpd / pdlang) | PASS |
| `delwrite~` `delread~` `delread4~` `vd~` with a `$0` name in the root file (hvcc mode: hvcc's root `$0`, 1001; sub-patches inherit it) | PASS |
| `tabreceive~` `tabread~` `tabread4~` `tabosc4~` beside a delay line in a sub-patch, no `tabwrite~` / `tabsend~` (libpd / pdlang) | PASS |
| A sub-patch box's connected signal outlets walked in outlet order in Pd's DSP sort, ties and nesting too (libpd / pdlang) | PASS |
| Pd's DSP order for `throw~` `catch~` `s~` `r~` queue `snapshot~` `tabreceive~` in or beside a signal sub-patch (libpd / pdlang) | PASS |
| `tabwrite~` `tabsend~` beside a delay line in a sub-patch, in Pd's DSP order, coupled by a signal path too (libpd / pdlang) | PASS |
| A control `tabwrite` / `array set` in a sub-patch or abstraction of a patch with a signal sub-patch, read by `tabread~` too (libpd / pdlang) | PASS |
| A `tabsend~` in a plain sub-patch of the root, in Pd's DSP order against its `tabreceive~` (libpd / pdlang; `tspl_*`) | PASS |
| A root `tabsend~` beside a block unit, in Pd's DSP order against its `tabreceive~` (libpd / pdlang; `tsun_*`) | PASS |
| A root `s~` / `r~` block send or `throw~` / `catch~` ring beside a block unit, in Pd's DSP order (libpd / pdlang; `srun_*`) | PASS |
| A `tabplay~` whose done outlet is connected beside a block unit (libpd / pdlang; `tpdu_*`) | PASS |
| That `tabplay~` when its signal feeds a block unit or an early `tabwrite~` (libpd / pdlang) | refused |
| A pd-mode `vd~` that reads its tick's samples in a cut tick's segment 0: its line written there (writer reads no unit) | PASS |
| That `vd~` when its line's writer reads a unit, another `vd~` of the line is later, or it is in a later segment | refused |
| A float into `osc~`'s frequency on the run-time queue sets Pd's whole step, its low 11 bits too (libpd and pdlang mode) | PASS |
| `osc~` in pdlang mode: 1-word only for a constant \|f\| >= max_sr/512 with an empty left inlet, else Pd's step (`osc-1word`) | PASS |
| `*~` -> `+~` as Pd's in libpd and pdlang mode: two float roundings, no fused multiply-add (hvcc fuses) | PASS |
| `sample-clock` (pdlang mode): a host message at its own sample; `del` `metro` `pipe` `line` on Pd's tick rule, integer sample clock | PASS |
| A control binop keeps its left operand; a bang into its left inlet sends `f1 op f2`, static and run-time | PASS |
| `trigger`'s `f` outlet on a non-float as Pd's: 0 for a bang or symbol, a list's first atom (a symbol is 0), a post for another selector | PASS |
| `trigger` (libpd / pdlang): another selector posts once per `f` / `s` / `l` outlet; a `float` message is its float (bare `float` 0) | PASS |
| `trigger`'s `l` outlet (libpd / pdlang): Pd's trigger_list, the message's atoms as a list (a bang the empty list); another selector posts | PASS |
| A float into `sel` / `route` (libpd / pdlang) as libpd's `==`: both zeros equal, a NaN takes a float box's first case, its symbol case is 0 | PASS |
| A one-case `sel` / `route` with its right inlet wired (libpd / pdlang, queue): libpd's `==` (a NaN matches); a host non-float posts as Pd | PASS |
| A one-case symbol `route` with its right inlet wired (libpd / pdlang, queue): Pd's symbol inlet sets the case | PASS |
| A list into a one-case `sel` (libpd / pdlang, static, queue): Pd's obj_list, atom 1 into the right inlet first, a wrong type its post | PASS |
| A one-case `route` with its right inlet wired (libpd / pdlang, queue): a `float`-led case message sent on as the float | PASS |
| A number list with `float` second (`2 float 4`) into a float `route` on the static schedule (libpd / pdlang): Pd's route_list | PASS |
| `sel` / `route` of mixed arguments (libpd / pdlang): every case typed by the first, a symbol case 0, a float case the empty symbol | PASS |
| `symbol <float>` (`[symbol 5(`, `[symbol $1(` fed a float or bang; libpd / pdlang): Pd's empty symbol, static, timed and queue | PASS |
| Duplicate cases of `sel` / `route` (libpd / pdlang): accepted, the first one matching; hvcc mode refuses them | PASS |
| A selector `sel` has no method for into it (libpd / pdlang): Pd's `select: no method for '<sel>'` post, nothing sent | PASS |
| A list into a multi-case `sel` (libpd / pdlang): Pd's obj_list, its first atom (a float or `symbol s`), the empty list the bang post | PASS |
| A control object's outlet into its own inlet (libpd / pdlang) as Pd runs it: connection order, a cold inlet, a hot-inlet loop that ends | PASS |
| A hot-inlet self-loop that never ends (libpd / pdlang, queue): stops at Pd's 1000 nested calls, posts `stack overflow`; hvcc mode refuses | PASS |
| `int` / `i` as Pd's pdint_float (libpd / pdlang): a value in (-1, 0) or -0 gives +0, static schedule and run-time queue | PASS |
| `int` / `i` (libpd / pdlang): a NaN or \|f\| >= 2^63 gives -2^63 as libpd's x86-64 cast, float, bang and `send`, static and queue | PASS |
| `send NAME` into `f` / `float` / `int` / `i` (libpd / pdlang): the value (an `int`'s truncated) to NAME's receives; Pd's no-such-object post | PASS |
| `symbol S` into `f` / `float` (libpd / pdlang): strtod's value stored and output, else Pd's couldn't-convert post; into `int` Pd's no-method post | PASS |
| `f` / `float` / `i` / `int` (libpd / pdlang): Pd's no-method post for another selector, `inlet: expected 'float'` for a symbol into the right inlet | PASS |
| A bang, the empty list or a list but one float into `f` / `float` / `int`'s right inlet (libpd / pdlang): `inlet: expected 'float'`, nothing stored | PASS |
| A constant `send NAME` message into `f` / `float` / `int` counts as a sender of NAME: `[r NAME]` kept under a listed rule, queue and static schedule | PASS |
| A selector an unnamed floatatom / nbx / slider / radio has no method for (libpd / pdlang): Pd's `<class>: no method` post, static and queue | PASS |
| A selector an unnamed value GUI has a method for (`set`, ...), or any into a `knob`'s or a named GUI's cell | refused |
| A synchronous message loop past Pd's 1000 nested outlet calls (libpd / pdlang, queue): `error: stack overflow`, the event's later sends dropped | PASS |
| `--max-message-depth=<n>` sets that loop's limit, 1..1000 (libpd / pdlang); 128 on thumbv7em, else 1000; hvcc mode ignores it | PASS |
| A duplicate `s~` / `catch~` name binds Pd's first-created object (a later `catch~` outputs zero); no `multiply defined` warning | PASS |
| A signal fan-in sums in Pd's DSP order (newest source first): sub-patches, abstractions, into `snapshot~` `threshold~` `env~` | PASS |
| Control binops / unops as Pd's x_arithmetic.c: `pow` `atan2` `div` `mod` `max` `min` `&&` `\|\|` `log` `exp`; a list sets f2 | PASS |
| Control `log` as Pd's binop: the base from its right inlet or argument (<= 0: natural log), a bang re-outputs; static and run-time | PASS |
| A float into an `rpole~` `rzero~` `cpole~` `czero~` (`_rev`) inlet sets its scalar; a `biquad~` list as `sigbiquad_list`, Pd's kernel | PASS |
| `biquad~` `set` / `clear` (its state words), `noise~` `seed`, static schedule and run-time queue | PASS |
| `threshold~` `ft1` (the state) and `set` at load or from the timed plan (Pd's `lo > hi` clamp; without four floats Pd's post, no change) | PASS |
| `delwrite~` `clear` in libpd / pdlang mode | refused |
| Control `line` as Pd's: each value once in double from the segment start, re-armed at `min(grain, ms left)`, grain <= 0 is 20; `stop`, `set`, lists | PASS |
| Control `line` fed from another line's grain ticks on the static loadbang schedule: jump, ramp, fan-out, a `del` (libpd / pdlang) | PASS |
| Control `line` whose tick feeds back into itself in the same instant (Pd overflows its stack) | refused |
| A fed `tgl` as Pd's: a bang sends the record's nonzero (arg 14 of 14; a 0 is 1) when off or NaN, else +0; a float is stored and sent | PASS |
| A fed init-on `tgl` with a nonzero other than 1 | refused |
| A vanilla alias as its target (`toggle` is `tgl`, `rdb` is `hradio`, a `page` sub-canvas is `pd`, ...) | PASS |
| A bare `tgl` `hsl` `vsl` `nbx` `hradio` `vradio` (no creation arguments) as Pd's defaults | PASS |
| `vu` as Pd's: rounded to hundredths in double, the int range, bad floats ignored, a bang sends the peak then the rms, starts at -101 | PASS |
| A `receive` message, a bang or symbol into a `vu`'s right inlet, a list whose second atom is no float | refused |
| `samplerate~` as Pd's: a bang sends the host's rate times the up- and down-sampling of the `block~` / `switch~` of its canvas and owners | PASS |
| A float, symbol or list into `samplerate~`; a `block~` / `switch~` around it with a symbol argument or a sampling that is no power of two | refused |
| `hdl` / `vdl` as Pd's old dial: (old, 0) then (index, 1) lists, list input (its first atom), `set`, the change flag messages, init, names as `hradio`'s | PASS |
| An `hdl` / `vdl` with send == receive name, cells outside 1..2048, or a record that is not the saved 15-atom one | refused |
| A named float GUI (libpd / pdlang): send == receive (`hsl` `vsl` `nbx` radios, init clear, unfed) a float / `set` stores, a bang sends | PASS |
| Value GUIs sharing one receive name (libpd / pdlang, a `floatatom` and an `nbx`): each lowered, fed newest-created first as Pd's bus | PASS |
| The same under `-fhost-gui`, listed boxes each reported and taking its own action; a listed radio starts at its saved value, an init-flagged slider, `nbx` or radio at its init value | PASS |
| A GUI with a receive name, no send name and no connection out (libpd / pdlang): no effect, its receive name a host entry | PASS |
| A send == receive GUI (libpd / pdlang) with its init flag or an input, a `tgl`, `bng`, `knob` or old dial | refused |
| `trace` as Pd's x_interface.c: any message passes at an `int` count <= 0; a positive count posts Pd's error once, resets, sends nothing | PASS |
| `trace` in libpd / pdlang mode: its count inlet connected in a patch with a `set-tracing` message (Pd's backtrace) | refused |
| `savestate` as Pd's g_readwrite.c: `#A saved` records out of the list outlet before any loadbang, its posts, no bang | PASS |
| An `#A saved` record Pd sends to no abstraction instance (an array, a `text define`, nothing), or one holding a `$` | refused |
| `fudiformat` / `fudiparse` as Pd's x_misc.c at load: bytes, messages, escapes, Pd's dollar and no-method posts | PASS |
| `fudiformat` / `fudiparse` on the run-time queue (a run-time-length list) | refused |
| `oscformat` / `oscparse` as Pd's x_misc.c at load: address, `f i s b` types, `set` / `format`, `-n`, bundles, Pd's posts | PASS |
| `oscformat` / `oscparse` on the run-time queue (a run-time-length list); a bad creation `-f`; a read past the list | refused |
| `print` at load as Pd's: a symbol after a message's first atom quoted as `atom_string` quotes it (`;` `,` `\` space) | PASS |
| `stripnote` stores a list's velocity, 0 too (atoms past the second ignored) | PASS |
| `clip` as Pd's: args 0 0, `lo > f ? lo : (hi < f ? hi : f)` (lo > hi, NaN, zero's sign), a bang re-sends f, a list sets lo / hi | PASS |
| `delay` / `metro` / `timer` creation units that are a ms multiple (`sec`, `min`, `msec`, `per...`, tempo 0), static and run-time | PASS |
| Sample units (`samp`, `persamp`), the unit `ms` and a `tempo` message (to a delay / metro / timer / pipe, or in a patch that holds one) | refused |
| Control `expr` as Pd's x_vexp: long ints, `%g` atoms, int-converting `%` `<<` `&` `&&`, double functions, fast-math NaN rules; static and run-time | PASS |
| Control `expr`'s `expr_bang`: the last expression evaluated and output first, the one before it next (it sees what that output fed back) | PASS |
| Control `expr` `value` variables (libpd / pdlang): a bare name reads its `value` float, `NAME = e` stores it; no box: int 0, Pd's posts | PASS |
| Control `expr`'s `max` / `min` of a signed-zero tie as Pd's C (libpd.a's `-ffast-math` `maxss` / `minss` give the other zero), static and run-time | PASS |
| `expr` in libpd / pdlang mode: `$s`, tables, strings, other `=` stores, `drem`, Pd's functions hvcc's grammar lacks (`random`, `hypot`, ...) | refused |
| `expr~` as Pd's x_vexp: scalar subtrees as control `expr`, float vector elements, `cmpps` NaN compares, float libm, one `if` branch | PASS |
| `expr~` in libpd / pdlang mode: floats into `$v` / `$f` / `$i` inlets, `$f` / `$i` a scalar at each block, also in a reblocked canvas | PASS |
| `expr~` in libpd / pdlang mode: `$f1` / `$i1`, a signal or non-float message into `$f`, `$s`, tables, `value` names, `drem`, functions hvcc lacks | refused |
| `fexpr~` as Pd's x_vexp: per sample in box order, control `expr` typing, `$x` / `$y` history across blocks, float libm | PASS |
| `fexpr~` in libpd / pdlang mode: a fractional or run-time `$x` / `$y` index as Pd's eval_sigidx / cal_sigidx (128-sample history) | PASS |
| `fexpr~` in libpd / pdlang mode: floats into `$x` / `$f` / `$i` inlets, read from the next block on (`$i` as a long), unfed ones 0 | PASS |
| `fexpr~` in libpd / pdlang mode: a constant out-of-range index or `$y` index in (-1, 0), `$y` past the last expression, a method Pd posts about | refused |
| `fexpr~` in libpd / pdlang mode: `stop` / `start` / `clear [x# / y#]` / `set` into the left inlet, at load and from the run-time queue | PASS |
| `fexpr~` in libpd / pdlang mode: `$x1` after a bare `$y`, refused as vanilla Pd refuses it ("inlets can only have one type") | PASS |
| `fexpr~` in libpd / pdlang mode: inlet 1 typed by a bare `$y` last, a `$x1[-k]` before the block start reads 0, as Pd's | PASS |
| `fexpr~` in libpd / pdlang mode: a bare name (Pd's `value` variable) | refused |
| A box name vanilla Pd creates is its built-in class even beside a same-named `.pd` (libpd / pdlang; hvcc mode: the file) | PASS |
| `table NAME [SIZE]` (libpd / pdlang): Pd's points, 100 when absent or below 1, a fractional size truncated | PASS |
| `tabread~` `tabread4~` as Pd's d_array.c over a read-only table: x86 truncation, both clamps, libpd.a's 4-point order, Pd's sizes | PASS |
| `tabread~` `tabread4~` in libpd / pdlang mode: a table loaded, sent to or written writer-first beside an earlier reader, many names | refused |
| `tabread~` `tabread4~` as Pd's tabread_tilde_set: a constant `set NAME` re-targets the reader among the patch's tables, from the next block | PASS |
| `tabread~` `tabread4~` as Pd's arrayvec_set: a run-time `set $k` re-targets the reader; an id no table binds posts no such array once, then reads 0 | PASS |
| `tabread~` `tabread4~` as Pd's arrayvec_set: a `set` naming no table, a bare `set`, a `set <float>` post as Pd does, then read 0 | PASS |
| A float into `tabread4~`'s onset inlet in libpd / pdlang mode (static schedule or run-time queue): its Pd scalar, a message-driven `sig~` | PASS |
| `tabwrite~` as Pd's d_array.c: `bang` / `start` / `stop`, staged per tick, read back by `tabread~` / `tabread4~` run before it | PASS |
| `tabwrite~` as Pd's tabwrite_tilde_set: a constant `set NAME` re-targets the writer among the patch's tables, from the next block | PASS |
| `tabwrite~` as Pd's arrayvec_set: a run-time `set $k` re-targets and stops the writer; an id no table binds posts no such array once | PASS |
| `tabwrite~` as Pd's d_array.c, run before all its `tabread~` / `tabread4~` readers: the whole tick's writes are read in the same tick | PASS |
| `tabwrite~` no source can start (`bng` boxes nothing fires) is not a writer of its table: a second, live writer is still refused | PASS |
| `tabwrite~` whose every message never fires: dropped with its chain and the signal boxes feeding only it (`-Wnever-fires`) | PASS |
| `tabwrite~` in libpd / pdlang mode: readers on both sides or of another class after it, a float `set`, two started writers, a float in | refused |
| `tabwrite~` run before its readers beside a block unit or a `block~` canvas, or whose input reads a reader of its table | refused |
| `tabwrite~` `tabread~` `tabread4~` in a plain signal sub-patch, read before written: the sub-patch sorts as one box of its parent | PASS |
| `tabosc4~` as Pd's d_osc.c: the UNITBIT32 phase, its tick-end wrap, libpd.a's 4-point order, 2^k + 3 point tables, a float or signal | PASS |
| `tabosc4~` phase inlet as Pd's tabosc4_tilde_ft1: a float sets the phase at the next tick start, the last one wins, any value | PASS |
| `tabosc4~` float frequency over a `tabwrite~`-written table, readers first: the float is its scalar, a source in Pd's DSP order | PASS |
| `tabosc4~` fed by a user's own `sig~ 0` (created last too): that `sig~` is a Pd object in Pd's DSP order, pdlang's inserted one is not | PASS |
| `tabosc4~` in libpd / pdlang mode: `set`, writer first (float or signal), a sub-patch, many names, a signal phase | refused |
| `tabplay~` as Pd's d_array.c: `bang` / float / list `onset length` / `stop`, x86 truncation, the limit, a written table read first | PASS |
| `tabplay~` right (done) outlet in libpd / pdlang mode: a bang at the next tick start after a play ends, none after `stop` | PASS |
| `tabplay~` in libpd / pdlang mode: `set`, a signal in, writer first, a sub-patch, many names, an outlet past the right one | refused |
| `tabplay~` in hvcc mode as Pd's class (`docs/DESIGN-compat.md`): messages and done bang at tick starts, over hvcc's tables; 12 rows >= 90 dB vs libpd | PASS |
| `tabreceive~` as Pd's d_array.c over a read-only table: the first min(points, 64) each tick, zeros after, no argument zeros, split ticks | PASS |
| `tabreceive~` over a read-only table in a `block~ N` canvas: the first min(points, N) each window, zeros after, a plain canvas beside it reads 64 | PASS |
| `tabreceive~` over a read-only table in a signal sub-patch of a patch with no `tabsend~`: the first min(points, 64) each tick | PASS |
| `tabreceive~` over a table one message-driven `tabwrite~` writes after it in Pd's DSP order (root or sub-patch): the table as at the tick's start | PASS |
| `tabreceive~` in a `block~ N` canvas or a plain sub-patch over a `tabwrite~`-written table: the first min(points, N) as at the tick's start | PASS |
| `tabreceive~` over a table a control `tabwrite` / `array set` writes, at the root or in a `block~ N O` canvas: min(points, N) current points | PASS |
| `tabreceive~` and its readers over a table `loadbang -> [const V( -> [s NAME]` fills at load: every point V from the first tick | PASS |
| `const [g]` sent to a table something reads (libpd / pdlang): every point g (0 with none) at message time, queue and loadbang routes | PASS |
| `const` into a table a control `tabwrite` or one `tabsend~` (with a control `tabread`) writes: one more writer of its cells, in message order | PASS |
| A `[$0] -> [; $1-NAME ...(` message box whose `[$0]` only bangs reach (libpd / pdlang): its `$1-NAME` is `<$0>-NAME` | PASS |
| An atom with several dollars (`$1-$10`) expanded as Pd's binbuf (libpd / pdlang): one past the arguments stays as written | PASS |
| A box argument with an escaped dollar (`\\\$0-x`) kept as Pd's plain symbol `$0-x`; beside a plain `\$N` every `$` expands (libpd / pdlang) | PASS |
| A send / receive name or `sel` case with a literal `$` (`\\\$0-rm-1`, libpd / pdlang), static and by run-time id; kept `\$2` and `\\\$2` one bus | PASS |
| A `sel` case with a kept dollar; a send / receive name or `sel` case with another backslash or a quote | refused |
| An object box's unescaped `$<digit>` (libpd / pdlang, `[s a$1]`) as Pd loads it, a whole `$1` 0; hvcc mode refuses one in a send / receive / sel | PASS |
| A canvas GUI method (`vis` `dirty` `goprect` `donecanvasdialog`) sent to `pd-<name>` dropped, `canvas-gui-method` warning (libpd / pdlang) | PASS |
| A `loadbang` sent to a `[pd <name>]` canvas name (`;` part or `[s pd-<name>]`, libpd / pdlang): Pd's `canvas_loadbang` order | PASS |
| That `loadbang` into a canvas holding a `clone` (libpd / pdlang): its instances' loadbangs again, in Pd's order | PASS |
| A `clone` fed by a box other than a message box (`[r]`, `[t a]`): compiled with a `clone-run-time-source` warning (libpd / pdlang) | PASS |
| A `clone` of a signal abstraction (libpd / pdlang): each `inlet~` into every instance, each `outlet~` the sum in Pd's instance order | PASS |
| A message an instance of a `clone` sends through its `outlet~` (libpd / pdlang) | refused |
| A `clone` of 256 instances with a `$0` table or a `metro` each, and a `clone` inside a `clone` (libpd / pdlang) | PASS |
| A `clone` whose instances need more than the queue's 1024 dispatch targets (1024 `metro`s) | refused |
| A saved `clone`'s `#A set` / `#A saved` records (libpd / pdlang): each instance's `savestate` records, the start phase | PASS |
| A saved `clone`'s record holding a `$`, an `#A set` of a symbol, a record after one for a later instance | refused |
| That `loadbang` into a canvas with another class's `loadbang` method, recursing, a receive of the name, a root / abstraction name | refused |
| Any other message to a canvas name `pd-<name>` (`obj` `connect` `clear` ...) (libpd / pdlang) | refused |
| `poly` beside a user `x.pd` (libpd / pdlang): Pd's C class, which loads no file | PASS |
| `[r __hv_init]`, a send to `__hv_init`, a GUI receive named `__hv_init` (libpd / pdlang): an ordinary name, no init bang | PASS |
| An abstraction's symbol creation arguments on the static schedule (libpd / pdlang): `list append $1 $2` -> `list trim` -> `route` / `sel` | PASS |
| A constant symbol-selector message (`[-gain 0.5(`, `[$1 $2(`) into `route` / `sel` with symbol cases at load (libpd / pdlang, static) | PASS |
| `resize`, `sinesum`, `cosinesum`, `normalize` that only load time sends to a table something reads (libpd / pdlang): its points from the first tick | PASS |
| A run-time `normalize [f]`, f a constant or a `$1`, to a table something reads (libpd / pdlang): garray_normalize on its queue cells at message time | PASS |
| Another garray method (`read`, a run-time `sinesum`, ...), or a `normalize` with a symbol or 2 atoms, to a table something reads (libpd / pdlang) | refused |
| A list or `const` sent to a name a table and receives share (libpd / pdlang): Pd's bind order, receives created after the table first | PASS |
| A write to a name a table and receives share whose `#X array` cannot be placed (two arrays in one graph, an empty `[pd]`) (libpd / pdlang) | refused |
| `const` with a run-time or symbol argument, or into a table two `tabsend~` / a `tabwrite~` / a `soundfiler` write (libpd / pdlang) | refused |
| An `#X array` only load-time `resize N` sends (`s NAME`) reach (libpd / pdlang): N points from the first tick, the first saved ones kept | PASS |
| `tabwrite~` in a patch with a block unit (a `block~ N` canvas, FFT): staged per tick, committed after the units; readers run first | PASS |
| `tabreceive~` (libpd / pdlang): a second writer or a run-time resize, two names, no such table, a message into it, a `tabwrite~` sorted first | refused |
| `tabreceive~` in a `block~ N` canvas over a table a non-root `tabsend~` outside its region writes, or a `tabwrite~` table shorter than N | refused |
| `tabreceive~` in a `block~ N` region (N > 64; or a plain sub-patch of one) of a root `tabsend~`'s table, in Pd's DSP order (`txb_r*`) | PASS |
| `tabsend~` in a `block~ N` canvas (N < 64) read by a root `tabreceive~`: the last run's N points, in Pd's DSP order (`txb_s*`) | PASS |
| `tabsend~` as Pd's d_array.c: first min(n, points) samples a tick, 0 for `PD_BIGORSMALL`; a `tabreceive~` sees this tick's or the last by DSP order | PASS |
| `tabsend~` and `tabreceive~` of one `block~ N` canvas: min(N, points) a window, the receiver sees this window's or the last by the canvas's sort | PASS |
| `tabsend~` / `tabreceive~` in plain sub-patches of a `block~ N` canvas, beside a transform: members of its region, in Pd's DSP order | PASS |
| `tabsend~` (libpd / pdlang): two names, no such table, a second writer, a reader but `tabreceive~` / `tabread`, a message in, a root sub-patch | refused |
| A control `tabread` of a table one `tabsend~` writes (root or `block~ N O`): the min(N, points) points the canvas's last run stored | PASS |
| A control `tabread` of a `tabsend~` table (libpd / pdlang): two `tabsend~`, another writer or a non-`const` message, `tabread4` / `array` readers | refused |
| `tabsend~` in a `block~ N` region read outside it (measured orders: DESIGN-block-unit) | refused |
| A `block~ N` canvas with no `outlet~` whose `tabsend~` tables nothing names elsewhere: no effect, dropped; control boxes no source can fire | PASS |
| A `block~ N` canvas with no `outlet~` over a table read elsewhere, or a message into it from a live source (`loadbang`, a named receive) | refused |
| pd-mode `delread~` minimum delay with `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~` feeding its `delwrite~` | PASS |
| A timed-plan patch (`snapshot~` / `threshold~`): each `del` / `metro` / `pipe` event at the start of the tick holding its time | PASS |
| An infinite `del` time on the timed path (libpd / pdlang): never fires, as Pd's clock; a later finite time re-arms it | PASS |
| A timed timestamp reaching 2^32 samples, an infinite `pipe` time or a NaN `del` time on the timed path (libpd / pdlang) | refused |
| `value` `v` as Pd's x_connective.c: one float per name (sub-patches, abstractions, `$0`), 0 first; `s` / `;` set it in bind order | PASS |
| `value` `v` in libpd / pdlang mode with only loadbang-time inputs on the static loadbang schedule; a run-time input keeps the queue | PASS |
| A loadbang-time float into `lop~` / `hip~` cutoff, `bp~` centre / q, `vcf~` q on the static schedule (libpd / pdlang); a run-time one: queue | PASS |
| A static-schedule refusal of a box's class (libpd / pdlang): built on the run-time queue with the `queue-fallback` warning | PASS |
| That fallback where the queue handles a message otherwise than Pd (a list into `select`, `moses` or `spigot`'s right inlet), or `-Werror=queue-fallback` | refused |
| That fallback where a message `sig~` has no method for reaches a `sig~` (the warning names Pd's post, the queue drops it) | PASS |
| A loadbang `metro` counter saved after another refused box (libpd / pdlang / hvcc): the run-time queue, no `queue-fallback` warning | PASS |
| A nameless `value` `v` named once at load by one constant `symbol` (libpd / pdlang): that name's cell, bound after every creation-time receive | PASS |
| `value` `v` in libpd / pdlang mode: no name and no name inlet, a re-bind another object sees, `send`, a symbol, a name not one plain symbol | refused |
| `bag` as Pd's x_midi.c: velocity add, first-match remove, `-u`, bang / count / flush / clear / unique, lists `x v`, at most 32 elements | PASS |
| `bag` in libpd / pdlang mode: a creation flag other than `-u` is Pd's plain bag, without its `unknown flag` post | PASS |
| `bag` in libpd / pdlang mode: a number or two creation args, a symbol into inlet 1, a message reaching the bag from its own bang / flush output | refused |
| `poly` as Pd's x_midi.c: voice by the oldest freed serial, steal, `stop` in voice order, `clear`, `steal`, lists `x v`, up to 16 voices | PASS |
| `poly` in libpd / pdlang mode: a bang into its left inlet posts Pd's "no method for 'bang'" and sends nothing | PASS |
| `poly` in libpd / pdlang mode: 17 voices or more, `resize`, a symbol into inlet 1, a message reaching the poly from its own output | refused |
| `switch~` as Pd's d_ugen.c: off at load, a float at a tick start, off = zero `outlet~`s and no state advance; sub-patch, abstraction, root | PASS |
| Reblocking `switch~ N` in a sub-patch (libpd / pdlang; N = 2^k > 64, overlap 1): runs on a due tick while on, its rings run while off | PASS |
| A `switch~ N 2` / `4` sub-patch (libpd / pdlang): overlap-add at the run's head, as Pd's | PASS |
| A `switch~ N` sub-patch below one tick (libpd / pdlang): on / off as Pd's, a bang refused | PASS |
| `switch~` in libpd / pdlang mode: other reblocking, `set`, two per canvas, nested, an unmodelled class or message inside, a bang into state | refused |
| A host bang into a region `switch~`'s receive (libpd / pdlang): refused at the call, `pdlang_send` 0 | PASS |
| `block~ N [overlap]` in pd modes over `osc~` `phasor~` `noise~` `sig~` `cos~`, binops, `sqrt~` `rsqrt~` `clip~` `expr~`, FFTs, `framp~`: N-64 delay | PASS |
| A `set` into a sub-canvas `block~`, a float into a region binop's right inlet, only load time sends (`loadbang` `s` `r` `;`): as arguments | PASS |
| `block~ N 1 U` (U, N 2^k, N>=64) in pd modes: U x rate, 64U/N runs a tick or 1 per N/64U, `inlet~` `hold` `pad` `lin`, `outlet~` decimating | PASS |
| `block~ N 1 1/D` (D<=64, N 2^k) in pd modes: rate/D, 64/ND runs/tick or 1 per ND/64, ND-64 late, `inlet~` decimating, `outlet~` `hold` `pad` `lin` | PASS |
| The same through a nameless `floatatom` or two `r` of one name that reach apart (libpd / pdlang; a static-route `floatatom` stays refused) | PASS |
| The same with a number box receiving the name the patch also sends to, under the default receive rule (a readout, I07L) | PASS |
| The same with a GUI receive that is a host entry (`--host-receive-all`, named, an IEM GUI), two `r` into one sink, a `set` into the `floatatom` | refused |
| `lrshift~` in a region (libpd / pdlang): Pd's shift over the canvas's block length, clamped to [-N, N]; at the root the runtime runs the external | PASS |
| A run-time float (host, number box, the canvas's control boxes) into a region binop's right inlet or `clip~`'s bounds: from the next run | PASS |
| A message into another inlet of a region's signal object (`osc~`, `sig~`, a binop's left), a non-float | refused |
| `line~` in a region (libpd / pdlang): Pd's ramp in runs of the canvas, `sr * overlap / (1000 N)` ticks a ms, stepped once a run | PASS |
| `tabread4~` in a region (libpd / pdlang): a signal index, a constant `set NAME`, an onset float, each from the next run | PASS |
| A region `line~` read on both sides of a transform's unit | refused |
| `lop~` `hip~` in a region (libpd / pdlang), overlap 1: Pd's loop over the canvas's N samples a run, the flush after its last sample | PASS |
| `bp~` in a region (libpd / pdlang), overlap 1: Pd's coefficients at the patch's rate, the state flushed after each run | PASS |
| `vcf~` in a region (libpd / pdlang), overlap 1: a signal centre, both outlets, the state flushed after each run | PASS |
| `slop~` in a region (libpd / pdlang), overlap 1: Pd's slewing low-pass over the canvas's N samples, the flush after each run | PASS |
| `rpole~` `rzero~` `rzero_rev~` in a region (libpd / pdlang), any overlap: Pd's loops over N samples, `rpole~`'s flush after each run | PASS |
| `cpole~` `czero~` `czero_rev~` in a region (libpd / pdlang), any overlap: both outlets, `cpole~`'s flush after each run | PASS |
| `biquad~` in a region (libpd / pdlang), any overlap: Pd's direct form II, its per-sample flush | PASS |
| `samphold~` in a region (libpd / pdlang), any overlap: Pd's sample and hold over the canvas's N samples | PASS |
| `lop~` `hip~` `bp~` `vcf~` `slop~` in a region of overlap 2 / 4 (libpd / pdlang): coefficients at the canvas's rate, O times the patch's | PASS |
| A float into a region `lop~` / `hip~` cutoff or `bp~` centre / q (libpd / pdlang), from the queue or at load: from the next run | PASS |
| A float into a region `vcf~` q or `rpole~` / `rzero~` coefficient, a `[clear(` into a region `lop~` / `hip~` (libpd / pdlang): from the next run | PASS |
| A `[clear(` into a region `bp~` / `vcf~` (libpd / pdlang): their state 0 from the next run | PASS |
| A float into a region `slop~` / `rzero_rev~` scalar inlet, an unfed `lop~` / raw filter main inlet, a `[clear 1(` (libpd / pdlang): next run | PASS |
| A float into a region filter's signal inlet a signal feeds (libpd / pdlang): ignored, as Pd does | PASS |
| A `set` into a `hip~` / `bp~` / `vcf~` float inlet, region or root (libpd / pdlang): Pd's `inlet: expected 'float'` post, no change | PASS |
| A `set` / `clear` into `lop~`'s signal cutoff, region or root (libpd / pdlang): Pd's `inlet: expected 'signal'` post, no change | PASS |
| A loadbang-time symbol message into a signal object's inlet (`osc~`, a `*~` inlet, `vcf~` q, `lop~` cutoff; libpd / pdlang): Pd's post | PASS |
| A loadbang-time `pack` with symbol slots whose output reaches a signal object (through `route`, `unpack`; libpd / pdlang): static | PASS |
| The same `set` through `[s]` / `[r]`, region or root, at load or from the queue, beside a `clear` receive (libpd / pdlang): Pd's post | PASS |
| A root receive into a filter cutoff that a `set` and a float reach (libpd / pdlang): Pd's post for the `set`, the float sets the cutoff | PASS |
| That mixed receive in a region or with another target or receive of its name; a receive two selectors alone reach (libpd / pdlang) | PASS |
| A `clear` through `[s]` / `[r]` into `lop~` / `hip~` / `bp~` / `vcf~`, region or root, alone or beside floats a signal makes Pd ignore | PASS |
| A float into an unfed region `hip~` / `bp~` / `vcf~` main inlet; a receive mixing `clear` and floats into an unfed `lop~` | refused |
| `block~ N` below one tick (N 1 .. 32, 2^k): `lop~` `cos~` `wrap~` `samphold~` delay lines of block N, the `switch~` classes, no latency | PASS |
| In a `block~ N` canvas below one tick: `clip~` `rpole~` `cpole~` `rzero~` `rzero_rev~` `czero~` `czero_rev~` `biquad~` | PASS |
| `line~` in a `block~ N` canvas below one tick (libpd / pdlang): ramp counted in runs of N samples, stepped once a run | PASS |
| `lop~` `rpole~` `cpole~` in a `block~ N` canvas below one tick: `PD_BIGORSMALL` flush after each N-sample run, as Pd | PASS |
| In a `block~ N` canvas below one tick: a plain sub-patch or abstraction (at N), a `block~ M` canvas with M <= N (at M) | PASS |
| In a `block~ N` canvas below one tick: a `block~ M` canvas with N < M <= 64, once every M / N runs, its `inlet~` M - N samples late | PASS |
| In a `block~ N` canvas below one tick: a 2^k `block~ M` (M > 64) or `block~ M O` (O 2 or 4, hop >= N): a region, its `inlet~` M - N late | PASS |
| In a `block~ N` canvas below one tick: a `switch~` with no size or M <= N: its canvas's runs skipped while off, no latency | PASS |
| In a `block~ N` canvas below one tick: a 2^k `switch~ M` (M > N): a region at Pd's phase, its `inlet~` M - N late; off then on in one tick keeps the phase | PASS |
| In a `block~ N` canvas below one tick: a block above N not 2^k, a hop below N, a `switch~ M O`, a delay line beside a region or late `inlet~` | refused |
| In a `block~ N` canvas below one tick: a `vd~` / `delread4~` sorted after its `delwrite~`, lag `clamp(delay, 1, c_n - N)` | PASS |
| `fft~` `ifft~` `rfft~` `rifft~` in a `block~ N` canvas below one tick, N >= 4: 64 / N transforms of N points a tick | PASS |
| `framp~` in a `block~ N` canvas below one tick, N >= 4 (libpd / pdlang): Pd's loop over each run's N points | PASS |
| `env~` in a `block~ N` canvas below one tick, N = 1 .. 32, nested or beside a transform (libpd / pdlang): one message a tick | PASS |
| A transform below 4 points, nested or beside a delay line, and the other block-length classes, in a canvas below one tick | refused |
| A float into the main inlet of `vd~` / `delread4~` in libpd / pdlang mode: a constant delay (message-driven `sig~`); hvcc mode drops it | PASS |
| A float into a main inlet of `env~` `log~` `biquad~` `dac~` `s~` `throw~` `delwrite~`, `dac~` inlets 1.., no signal there (libpd / pdlang): Pd scalar | PASS |
| A float into the main inlet of `tabwrite~`, `tabsend~`, `vsnapshot~`, `writesf~` (libpd / pdlang) | refused |
| `block~` in pd modes: root, N not 64k/2^k<64, overlap 3, hop<64, down D>64/O>1, N!=2^k resample/FFT, offset, run-time `set`, nested, `tabwrite~` | refused |
| `clip~` in libpd / pdlang mode with a missing bound as Pd's 0 (no argument: zeros, one argument: the upper bound is 0) | PASS |
| `clip~` in libpd / pdlang mode with a lower bound above the upper one (arguments, `clip~ 0.25`, floats, a region): Pd's `CLIP_DO` | PASS |
| `clip~` in libpd / pdlang mode with a float into its main inlet and no signal there: a `sig~` (loadbang, host, `metro`), bounds by message | PASS |
| A message into the main inlet of `clip~` in hvcc mode, of `wrap~` `abs~`, or beside a signal edge; a `clip~` in a sub-patch or `block~` region | refused |
| `array` `define` `size` `sum` `get` `max` `min` as Pd's x_array.c over a read-only table: onset / count clamps, libpd's sum order | PASS |
| `array` in libpd / pdlang mode: a run-time resize value, `-k`, a relayed re-target, a run-time `get` range, a written `get` over 255 points | refused |
| `array` / `text` creation arguments Pd ignores (it posts a warning) dropped with an `extra-arguments` warning (libpd / pdlang) | PASS |
| `tabwrite` `array set` as Pd's d_array.c / x_array.c at run time, read by `tabread` / `array size`; `tabread`'s int-cast index clamp | PASS |
| `array` `sum` `get` `max` `min` over a table written at run time: a loop over its cells, run-time onset / count, libpd's sum order | PASS |
| `tabread~` `tabread4~` over a table a control `tabwrite` / `array set` writes at run time: read from its cells, Pd's index rules | PASS |
| `tabosc4~` `tabplay~` over a table a control `tabwrite` / `array set` writes at run time: read from its cells, Pd's play rules | PASS |
| Control `tabread4` as Pd's d_array.c, read-only or written at run time: x86 truncation, both clamps, libpd.a's 4-point order | PASS |
| `array` `quantile` `random` as Pd's x_array.c, read-only or written at run time: the weighted walk, its own creation-order seeds, `seed` | PASS |
| `array size` with a constant float as Pd's garray_resize_long: a length cell, old points kept, new ones 0, every control reader cut | PASS |
| `tabread~` `tabread4~` `tabosc4~` over a table `array size` resizes (libpd / pdlang): each tick at the table's current length | PASS |
| Over a resized table: `tabplay~`, `tabwrite~`; `tabosc4~` at a length not 2^k + 3 or beside `block~` / `pd-dsp-started` | refused |
| A constant `set` into a control `tabread` `tabread4` `tabwrite` (libpd / pdlang): a current-table cell, each float dispatched | PASS |
| A constant `symbol` into an `array` box's name inlet (libpd / pdlang): a current-table cell, each message into inlet 0 dispatched | PASS |
| An `array` re-target in libpd / pdlang mode: from a non-message box, a non-`symbol`, no table, a resized table, a `-s` struct box | refused |
| A run-time-written table (libpd / pdlang): a `tabsend~` / `tabwrite~` over it, a relayed `set`, a signal object over a resize, a signal sub-patch | refused |
| A run-time symbol (libpd / pdlang): an id into a static table, held by `symbol`, compared by `sel`, printed, through `t b` `t f` `spigot` `s` | PASS |
| A run-time symbol (libpd / pdlang) through `t s` `t a`, `pack s`, a `$1` message box, `route` (also a run-time selector) | PASS |
| `$1` of a constant `symbol x`, `route` on a symbol message, a one-argument `sel`'s right inlet (libpd / pdlang), as Pd's | PASS |
| The float of hvcc's "symbol" hash and a bare `symbol` into `del` / `sel` / `route` / `swap` (libpd / pdlang): Pd's; `del` / `swap` post no method | PASS |
| A run-time symbol (libpd / pdlang) into `unpack`, `f`, or a run-time selector into `sel` / `t f` | refused |
| A `[float <symbol>(` message box (libpd / pdlang): sends nothing, Pd's bad-arguments post (static, timed, queue) | PASS |
| A symbol or a wrong type into a float `pack` slot (libpd / pdlang): Pd's post, nothing set (static, timed, queue) | PASS |
| A message box's atoms past its selector's (libpd / pdlang): `[float 3 foo(` sends 3, `[bang 5(` bang, `[symbol foo bar(` symbol foo | PASS |
| `bang 7`, `float 3 4`, `symbol x 5` reaching any box (libpd / pdlang): Pd's bang, float, symbol method, out of `route` / `list trim` / an `inlet` | PASS |
| A `pack` symbol argument not led by `s` or `p` (libpd / pdlang): Pd's float slot holding 0, without its `bad type` post | PASS |
| A `pack` pointer slot, an argument led by `p` (libpd / pdlang) | refused |
| `text get` `text size` as Pd's x_text.c over a read-only `text define -k`: lines, fields, out-of-range lines, a shape dispatch | PASS |
| `text tolist`, `text search` (keys, relations, `range`), `text sequence` (`-g`, `-w`, `line` `step` `bang`) over a read-only text | PASS |
| `text set` `insert` `delete`, `text define` `clear` (libpd / pdlang): a written text in cells, its line shapes a fixpoint, 64 lines | PASS |
| `text define` `set` / `addline` from a message box (libpd / pdlang): its symbol atoms `;` / `,` (`\\\;` in the file) end lines | PASS |
| A message box's symbol atom `;` / `,` (libpd / pdlang): one atom of its message, printed `\;` / `\,` as Pd's `print` | PASS |
| A written text (libpd / pdlang): `text search` (keys, relations, `range`), `text get` with its field number / count from inlets | PASS |
| `text` client (libpd / pdlang): the name inlet fed a bounded run-time symbol id or a constant `symbol`, an unknown id posts Pd's line | PASS |
| `text fromlist` (libpd / pdlang): `text define`'s `set` of the list's atoms, a bang clearing the text | PASS |
| A bang into `text get` / `text delete` (libpd / pdlang): Pd's "no method for 'bang'" post, nothing sent | PASS |
| `text` in libpd / pdlang mode: an unterminated `fromlist` list, `sort`, the pointer outside `print`, `sequence`'s name inlet, `auto` / `tempo` | refused |
| A written text (libpd / pdlang): `tolist`, `sequence`, more than 64 shapes, `-k` lines past 64 | refused |
| `makefilename` (libpd / pdlang): glibc's strings of a constant, of an analysed bounded float or of a finite symbol set, as ids | PASS |
| `makefilename` (libpd / pdlang): an open input, a run-time `set` format, two conversions, `%p`, a float conversion or `%s` of a run-time float | refused |
| `makefilename` (libpd / pdlang): a run-time string holding a space, `;`, `,`, `\` or `$` and a digit; refused past Pd's print buffer | PASS |
| `print` on the run-time queue (libpd / pdlang): each symbol after the selector written as Pd's `atom_string` quotes it | PASS |
| `makefilename` `set` among the constant `set <format>` boxes connected to it (libpd / pdlang): a format cell, each message dispatched | PASS |
| A run-time send name (libpd / pdlang): a nameless `s` right inlet, a `;` target `$k`, a nameless `v` name inlet, a switch over bound names | PASS |
| A run-time send name (libpd / pdlang): an open id set, a name a table / text / delay line binds, a `;` target `$k` that is no symbol | refused |
| A timer-driven nameless `s` whose driver's receive has an in-patch sender (libpd / pdlang): on the queue, exact + trace vs libpd | PASS |
| A nameless `s` whose name cell can hold its own driver's receive name (a loop through the send) | refused |
| A sent plain receive beside a nameless `s` is a host receiver (libpd / pdlang, `--host-receive-all`, `--host-receive`); an unsent one is not | PASS |
| `floatatom` `set` (libpd / pdlang) as Pd's gatom_set: the first atom stored (a symbol is 0), no output; an empty `set` does nothing | PASS |
| `nbx` `set` (libpd / pdlang, a named `nbx`) as Pd's my_numbox_set: the float stored, no output, atoms after it not read | PASS |
| A `set` into a plain `f`, a `floatatom` with neither name, an `nbx` with no name, (libpd / pdlang) | refused |
| A `set` message box no path of which reaches a table object leaves `tabwrite~` / `tabreceive~` tables as they are (libpd / pdlang) | PASS |
| Run-time queue (libpd / pdlang): `set` into a message box as Pd's message_set, floats of any count (empty box, bare `set`), sent by a later bang | PASS |
| Run-time queue (libpd / pdlang): a `set` of constant symbols and floats into a box of floats and symbols, sent as Pd's message_set by a bang | PASS |
| Run-time queue (libpd / pdlang): `add*` into a message box; a run-time symbol `set`, a `set` via another object, a box with `$k` `,` `;` `send` | refused |
| Run-time queue (libpd / pdlang): `list append` / `prepend` / `split` right inlet set at run time in the creation atoms' shape, floats in cells | PASS |
| Run-time queue (libpd / pdlang): a `list append` / `prepend` / `split` right-inlet message of another shape (a run-time length or symbol) | refused |
| Static schedule (libpd / pdlang): `list store <atoms>` as Pd's stored list; a bang into a bare `list length` / `list split` as Pd's empty list | PASS |
| Static schedule (libpd / pdlang): `list store` get / set / insert / delete / append / prepend / send as Pd's, its console posts as error lines | PASS |
| Static schedule and timed path (libpd / pdlang): `list store` `send` into receives feeding any object, in Pd's bind order | PASS |
| Static schedule (libpd / pdlang): a symbol into `list split`'s point (Pd's inlet post), a `list` fed back into its own right inlet | PASS |
| Run-time queue (libpd / pdlang): `list store` list method, `send NAME` and constant `get`, its right inlet fed by constant message boxes | PASS |
| Run-time queue (libpd / pdlang): `list store` set / insert / delete / append / prepend, a run-time right-inlet list | refused |
| `soundfiler read` embedded (libpd / pdlang): Pd's flags, sizes, zeroing, info list, frames and posts at load, bit-exact floats | PASS |
| `soundfiler read` by the host at load (libpd / pdlang, queue): outlets, fixed tables, `-resize` into `tabread4~`, `array size`, `array get o c` | PASS |
| A host read in a sub-patch beside a signal sub-patch, or sent through a `;` message into `[r]` (libpd / pdlang, queue) | PASS |
| Readers of a host-loaded `-resize` table (libpd / pdlang, queue): `array sum` / `max` / `min` (any range), control `tabread` / `tabread4` | PASS |
| A writer or walk (`tabwrite`, `array set` / `quantile` / `random`), `array get` with no count, of a host-sized table; `-resize` on the render ABI | refused |
| `soundfiler` `write`, `-ascii`, `-raw`, a read after load, a usage error, no such table, CAF / NeXT / 8-bit / 64-bit files | refused |
| `pd @hv_obj <type>` boxes whose canvas holds a box (heavylib's, with lets or none) compiled as Pd's sub-patch `@hv_obj` (libpd / pdlang) | PASS |

## Rollup

| Metric | Count |
|---|---|
| Signal objects whose Parser cell is not `none` | 93 of 94 listed |
| Signal objects `inf` on native and wasm | 62 |
| Signal objects with a `FAIL` cell | 0 |
| Control objects whose Parser cell is not `none` | 148 of 149 listed |
| hvcc verbatim `tests/test_control.py` vectors passing native + wasm (trace) | 99 of 108 |
| hvcc verbatim `tests/test_midi.py` vectors passing native + wasm (trace; `tests/cases/hvmidi.mk`) | 13 of 14 |
| hvcc verbatim `tests/test_midi_out.py` non-skipped vectors passing native + wasm (trace; `tests/cases/hvmidi.mk`) | 13 of 13 |
| hvcc verbatim `tests/test_signal_cyclone.py` non-skipped vectors passing native + wasm (trace; `tests/cases/hvcyclone.mk`) | 13 of 13 |
| hvcc verbatim `tests/test_control_expr.py` vectors passing native + wasm (trace) | 47 of 48 (47 run) |
| hvcc verbatim `tests/test_signal_expr.py` vectors passing native + wasm (trace) | 48 of 50 (48 run) |
| hvcc `tests/pd/control_expr` vectors line-exact vs libpd in libpd and pdlang mode (trace) | 47 of 48 (47 run) |
| hvcc `tests/pd/signal_expr` vectors line-exact vs libpd in libpd and pdlang mode (trace) | 45 of 50 (48 run) |
| hvcc `tests/pd/control_expr` vectors >= 90 dB by value vs libpd in libpd and pdlang mode (trace) | 47 of 48 (47 run) |
| hvcc `tests/pd/signal_expr` vectors >= 90 dB by value vs libpd in libpd and pdlang mode (trace) | 48 of 50 (48 run) |
| hvcc verbatim `tests/pd/signal/*.pd` passing native + wasm | 15 of 16 |
| hvcc verbatim `tests/pd/speed/*.pd` passing native + wasm (audio) | 9 of 10 |
| OwlProgram patches passing native + wasm (audio + trace) | 3 |
| FascinationMachine patches passing native + wasm | 5 of 5 |
| OWL patch library patches matching hvcc native + wasm (`ci/run.sh plib`, silent ones included) | 61 of 69 |
| Objects with Parser `full` | 48 |
| Objects fully compliant | 48 |

## Maintenance protocol

1. A change edits the rows whose status its measurement moved, and adds a row when an object is
   first touched, in the same commit, and regenerates `docs/OBJECTS.md`
   (`python3 tests/tools/gen_objects.py > docs/OBJECTS.md`); `ci/run.sh example` fails when they disagree.
2. Set the "Last updated:" line to the date of the change (`Last updated: YYYY-MM-DD`);
   `tests/tools/gen_objects.py` copies its value into `docs/OBJECTS.md`'s header and stops on a file
   without the line. That one line is the only history in this file.
3. Cells hold legend values or a short role, nothing else: no notes, numbers of patches,
   dates, explanations or retained old text. Keep every table row under
   160 characters.
4. Narrative, evidence and measurements do not go here: a design and its measured numbers go in
   the `docs/DESIGN-*.md` page of its subject (a pdlang-mode deviation in `docs/DESIGN-compat.md`).
5. A regression is `FAIL <N> dB` in the cell (never a silent downgrade to `none`).
6. Derive the Rollup counts from the tables every time you edit them.
7. The row set follows hvcc `core/hv2ir/HLang*.py`; reconcile it when hvcc moves.
