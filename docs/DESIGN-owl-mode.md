# pdlang design: the OWL target (device flags, formerly the `owl` compatibility mode)

> **SUPERSEDED FRAMING — redesign of 2026-11-17 (operator, answering ESC13).** Owl is NO LONGER a
> compatibility mode. `-fcompat=owl` is dropped. "Owl" becomes a TARGET built with host-agnostic flags
> on `pdlang` (default) or `hvcc` mode:
> `--target=thumbv7em-none-eabihf` + `-fmath=host` + `-fprecision=single` + `-ffast-math`.
>
> - **`-fmath=host`**: the object CALLS named host maths imports (`pdlang_expf` / `pdlang_logf` /
>   `pdlang_powf` / `pdlang_sinf` / `pdlang_cosf`, maybe `exp2f` / `log2f`) instead of inline libm /
>   intrinsics. The OWL wrapper (OwlProgram `PdlangSource/PdlangPatch.cpp`, branch `feature/pdlang`,
>   which builds with MAINLINE hvcc 0.17.3, not the fork) maps them to `fast_*` / CMSIS; the tables are
>   loaded from FIRMWARE as a resource. pdlang embeds NO table data. Other hosts (Daisy, web, desktop
>   harness) map them to their own functions or libm.
> - **`-fprecision=single`**: hvcc mode already IMPLIES single precision; this flag brings that trade to
>   the pd modes (default double). Both inexact flags use tolerance gates (max error, cents); the default
>   build keeps exact-parity gates.
> - **The fork is dropped.** OwlProgram now builds with mainline hvcc, so the fork's behavioural deltas
>   (§2.2: cos5, pack-drop, MIDI numbering, @owl) are gone — there is no fork to follow (ESC13 Q3 moot).
> - **Backlog:** `-fmath=host` (8438fc51), `-fprecision=single` (a0ed1915), tolerance gates (4c5379f4),
>   delete fork internals (5c32be16), remove `CompatMode::Owl` (0c7c4f04). Order: flags first, then delete.
>
> Everything below is the OLD fork-pinned design, kept because §2.1's kernel measurements remain the spec
> for what `-fmath=host` must map to. The `-fcompat=owl` mode and O-rules O4/O6/O8/O10/O14 it describes are
> superseded and scheduled for removal per the backlog items above. Read §1–§6 below as history, not the
> current target.

## Maths on the device

The OWL build gets its maths from the host: `pdlang -c --target=thumbv7em-none-eabihf -fcompat=pdlang|hvcc -fmath=host`
(CLI.md `-fmath=`; the contract is USER-GUIDE.md "Maths from the host" and STATE-ABI.md "Maths imports"). The object then
leaves `pdlang_<libm name>` undefined for each transcendental function it uses (hvcc mode: `pdlang_expf`, `pdlang_logf`,
`pdlang_powf`, `pdlang_sinf`, ...; the pd modes also the double `pdlang_exp`, `pdlang_log`, `pdlang_pow` of `mtof~`,
`ftom~`, `dbtorms~` and the control maths), and the OWL wrapper, OwlProgram branch `feature/pdlang`
`PdlangSource/PdlangPatch.cpp`, maps them to OwlProgram's kernels: `pdlang_expf` -> `fast_expf`, `pdlang_powf` ->
`fast_powf`, `pdlang_logf` -> `fast_logf`, `pdlang_sinf` / `pdlang_cosf` -> `arm_sin_f32` / `arm_cos_f32` (section 2.1's
table; a double import through the float kernel, or libm, as the wrapper chooses), whose tables the firmware provides at
run time. pdlang embeds no table. At `feature/pdlang` 7b2f97c the wrapper has no such map yet (it defines the ABI's
weak entry points and the EHABI stubs only), so an `-fmath=host` object does not link there until it does. The
undefined symbols of the six operator rows (mtof~, ftom~, dbtorms~, `expr~ pow`, `expr~ sin`, exp~, in pdlang and hvcc
mode) are the imports and no libm name; without the flag they are libm's. Because the device's kernels are not libm,
such a build is checked with tolerances, not bit-exactly (backlog 4c5379f4); with the libm map
(`examples/host-c/hostmath_libm.c`) it is the default build's output exactly (`harness/hostmath_check.sh`).

What `-fcompat=owl` must match, what that reference is made of, and the ordered steps that build and check it. This is
DEL6's (on-device OWL) mode: the loop repo's GOALS.md modes table row `owl` | OwlProgram's fast maths | OwlProgram's
hvcc fork | tracked, and DEL6's acceptance check "`-fcompat=owl` matches the OwlProgram hvcc fork's output on those
patches". Operator decision D119: `owl` mode turns `-ffast-math` on by default.

Every claim below is measured or cited; what is not known is marked **unknown**. The runs, scripts and diffs are in the
loop's evidence dir `.10km/evidence/cycle190-worker3-fr5xfodc/` (cited as `EV/`; `EV/README.md` lists each file).

Names used below:

- **the fork**: `pingdynasty/hvcc` at 548f94c (2021-09-04), the `Tools/hvcc` submodule of OwlProgram master b995f4c,
  Python 2.7. On this host: `/work/crew/workspace/OwlProgram/Tools/hvcc`. Fork paths below are
  relative to its root (`generators/ir2c/static/HvMath.h`).
- **mainline**: hvcc 0.17.3 (Wasted-Audio 6fa166d), the hvcc-mode oracle `$PDLANG_HVCC_SRC`; paths relative to its
  `hvcc/` package dir.
- **OwlProgram**: RebelTechnology/OwlProgram master b995f4c, the build that links a patch for the pedal; read with
  `git show master:<path>` (the checkout's work tree is a v3 branch whose `heavy.mk` already calls mainline).
- **the library**: the OWL patch library `$PDLANG_PLIB_SRC`, 70 patches with a source file
  (`harness/plib/main-files.txt`). This is the "OwlProgram corpus" of DEL6 (`owl_patch_index.csv` lists 104 `pd` /
  `pd*` entries; the 70 are those with a downloadable source, `harness/plib/INVENTORY.md`).

## 1. Summary

1. **The fork changes no maths kernel.** Its own commits on top of Enzien's 2018 hvcc (`git diff 30e4732 548f94c`,
   `EV/fork-own.stat`, 17 files) are the `@owl` annotations, MIDI channel selection and `midiin` / `midiout`, and one
   template line. Its C runtime's scalar code (`HV_SIMD_NONE`, the branch Cortex-M runs) equals mainline's for all
   48 shared `HvMath.h` functions (`EV/hvmath_scalar.txt`).
2. **"OwlProgram's fast maths" is OwlProgram's, not the fork's.** OwlProgram master's `heavy.mk` copies its own
   `HeavySource/HvUtils.h` and `HeavySource/HvMessage.c` over the fork's output, and builds with `-DARM_CORTEX -O3
   -ffast-math`. Under `ARM_CORTEX` that `HvUtils.h` maps hvcc's `hv_sin_f` / `hv_cos_f` to CMSIS-DSP's 512-point
   table kernels, `hv_pow_f` / `hv_exp_f` / `hv_log_f` to OwlProgram's lookup-table `fast_powf` / `fast_expf` /
   `fast_logf`, `hv_sqrt_f` to `arm_sqrtf` (0 for negative input), and `hv_fma_f` to `(a*b)+c`. These are far from
   libm: `fast_powf` is off by up to 1.5 % (40.9 dB SNR over `pow(2, y)`), `fast_expf(0)` is 1.0054 (section 2.1).
3. **The fork is also an older hvcc** than 0.17.3, and some of its library abstractions and runtime differ from
   mainline's in ways that change audio: `cos~` (and `vcf~`, built on it) is a 5th-order series, 67 dB from mainline's
   9th-order one; `line~`'s `stop` after a finished ramp; `tabplay~` is a stub; MIDI inputs number channels
   differently. Section 2.2 lists every one with its fork file:line.
4. **The patch set.** The fork generates C for all 70 library patches, mainline for 69 (MelSputter fails in pd2hv);
   their IR has the same object counts on 34 patches (`EV/ir_compare.txt`). 34 of 70 reach at least one OWL table
   kernel; 25 reach none and have mainline's IR. pdlang's hvcc mode matches mainline on 50 (42 MATCH, 8 MATCH-SILENT)
   and refuses 19 (section 5).
5. **The reference** is the fork's C for a patch plus OwlProgram's two overriding files and its kernels, compiled
   natively with OwlProgram's flags. It needs Python 2.7 in the image and OwlProgram mounted (section 3).
6. **The mode** is hvcc mode plus the kernel list of section 4, plus `-ffast-math` on by default. Its bar (C1) is the
   SNR cluster, >= 90 dB per row against the fork's native build, as G1 holds hvcc mode against mainline.

## 2. What the fork's OWL build changes against hvcc 0.17.3

### Diff method

The two hvcc trees share no git history: the mainline checkout is a shallow clone of one commit, and the fork's root
commit 34afb0d is Enzien's 2018 import. So the account has three parts (scripts and outputs in `EV/`, `EV/README.md`):

1. The fork's own commits: `git diff 30e4732 548f94c` in the fork (30e4732 is the last Enzien commit, a merge of
   enzienaudio/hvcc master; every later commit adds OWL support) -> `EV/fork-own.diff`.
2. The fork tree against mainline: a plain `diff -r` with the fork's root mapped onto mainline's `hvcc/` package dir,
   over `core/`, `generators/ir2c/` and `interpreters/pd2hv/` (`EV/treediff.sh` -> `EV/treediff/`): 141 files differ,
   34 exist on one side only. `HvMath.h` is compared at the scalar branch (`EV/scalar_branches.py`).
3. The two generated IRs per library patch (`EV/fork_plib.sh`, `EV/main_plib.sh`, `EV/ir_compare.py`): hvcc's object
   IDs are random per build, so the C is not diffed as text; the IR's object-type counts are. Every count difference
   is attributed to a row below or marked unattributed.

Most of the ~100 differing Python files differ only by the Python 2 -> 3 port (type hints, f-strings, `cls`, pydantic
IR types; e.g. `generators/ir2c/SignalPhasor.py`, `SignalLine.py`). They are classed packaging by part 3: where the IR
counts agree, the IR objects are the same.

### 2.1 Maths kernels (OwlProgram's `ARM_CORTEX` build, not the fork)

The fork's `HvMath.h` scalar functions call the `hv_*_f` macros (`generators/ir2c/static/HvMath.h:74-699`; e.g.
`__hv_sin_f` :155 `*bOut = hv_sin_f(bIn)`, `__hv_log2_f` :74 `1.442695040888963f * hv_log_f(bIn)`, `__hv_rsqrt_f`
:276 `1.0f/hv_sqrt_f(bIn)`, `__hv_fma_f` :673 `hv_fma_f(...)`), and so do the control objects
(`HvControlUnop.c:24-41`, `HvControlBinop.c:55-57`), `env~` (`HvSignalEnvelope.c:69`, `hv_log_f`) and the biquad
coefficients (`HvSignalBiquad.c:138-151`, `hv_sqrt_f`). The fork's own `generators/ir2c/static/HvUtils.h:237-257`
maps them to libm, as mainline's does. OwlProgram replaces that file (`heavy.mk` on master: `cp -f
$(HEAVYSRC)/HvUtils.h $(HEAVYSRC)/HvMessage.c $(BUILD)/Source`); its `HeavySource/HvUtils.h` (`EV/owlprogram-master-HvUtils.h`)
under `ARM_CORTEX` (set by `compile.mk`, `CPPFLAGS += -DARM_CORTEX`) has:

| Kernel | OwlProgram `HvUtils.h` | Implementation | Error vs double libm (`EV/kernel_err.txt`) |
|---|---|---|---|
| sin | :247 `hv_sin_f(a) arm_sin_f32(a)` | CMSIS-DSP `arm_sin_f32.c`: `in = x * 0.159154943092f`, wrap to [0, 1), 512-entry `sinTable_f32` (decimal literals, 8 digits), `(1-fract)*a + fract*b` | max 1.89e-05 on [-2pi, 2pi] (97.2 dB); 8.98e-05 on [-1000, 1000] (90.1 dB). glibc `sinf`: 2.98e-08 (153.7 dB) |
| cos | :248 `hv_cos_f(a) arm_cos_f32(a)` | the same with `+ 0.25f` before the wrap | max 1.89e-05 on [-2pi, 2pi] (97.2 dB) |
| exp | :251 `hv_exp_f(a) fast_expf(a)` | `basicmaths.c` `powFastLookup(x, M_LOG2E, table, 6)`: builds the float's bits as `(int)(x * 2^23 * log2(e) + 127 * 2^23)`, replaces the mantissa by a 64-entry table (`fastpow.c`) | max rel 5.4e-03 on [-10, 10] (50.1 dB); `fast_expf(0)` = 1.00542986; out of range garbage: `fast_expf(-100)` = -4.3e+33, `fast_expf(100)` = -6.4e-41 |
| pow | :250 `hv_pow_f(a, b) fast_powf(a, b)` | `powFastLookup(y, fast_logf(x) * M_LOG2E, ...)` (`basicmaths.c:121-123`; its `logf` is `fast_logf` under `-ffast-math`, `basicmaths.h:127-128`) | `pow(2, y)` on [-5, 5]: max rel 1.53e-02 (40.9 dB); `pow(x, 2.5)` on [0.01, 10]: max rel 1.01e-02 (48.2 dB) |
| log | :252 `hv_log_f(a) fast_logf(a)` | `fastlog.c` `icsi_log`: `(exponent + table[top 8 mantissa bits]) * ln 2`, 256-entry table (decimal literals, 7 digits) | max abs 1.95e-03 (77.5 dB on [1e-3, 1e3], 54.3 dB on [0.5, 2]); `fast_logf(-1)` = 0.00195 (no NaN), `fast_logf(0)` = -88.03. `log2` (`__hv_log2_f`, `HV_UNOP_LOG2`) and `log10` are `const * fast_logf` |
| sqrt | :249 `hv_sqrt_f(a) arm_sqrtf(a)` | `basicmaths.c:78-86` -> CMSIS `arm_sqrt_f32` (`dsp/fast_math_functions.h:253-283`): `sqrtf(x)` for `x >= 0`, else 0 (NaN too) | exact for x >= 0 |
| fma | :283-284 `hv_fma_f(a, b, c) ((a*b)+c)` | unfused in the source; with `-ffast-math` (`-ffp-contract=fast`) GCC may fuse it into `vfma.f32` on Cortex-M4: **unknown** per site until an object is disassembled | - |
| min / max | :242-243 `fminf` / `fmaxf` | under `-ffast-math` GCC inlines them (`vcmp` + `vsel`); the NaN case differs, as `docs/OWL-PROFILING.md` section 8.4 measured for LLVM's `nnan` | - |

`basicmaths.h:103-132` (included by that `HvUtils.h`, :42-43) also `#define`s `sinf` / `cosf` / `powf` / `expf` /
`logf` / `log2f` / `log10f` / `exp2f` (the last five only under `-ffast-math`) to the same kernels, so a direct libm call
anywhere in the generated C takes them too; `sqrtf` stays libm (`basicmaths.h:108` is commented out).

The tables: `fast_log_set_table` / `fast_pow_set_table` are called by OwlProgram's `Source/system_tables.cpp:8-24`,
which asks the firmware for its own tables (`SYSTEM_TABLE_LOG` "SLG", `SYSTEM_TABLE_POW` "SPW") and falls back to
`FastLogTable.h` (precision 8) / `FastPowTable.h` (precision 6). **Unknown:** whether OpenWare v22.2.0 (the pedal's
firmware) provides its own tables and at which precision; OpenWare is not on this host. The native oracle uses the
fallback tables.

Which library patches reach these kernels (`EV/kernel_use.txt`, from the fork's generated C): 34 of 70 reach at least
one of sin / cos / exp / pow / log / sqrt (pow 26 patches, sqrt 20, cos 16, exp 9, log 8, sin 6); 53 have a
`__hv_fma_f`, 54 a min / max.

### 2.2 The fork's hvcc against 0.17.3 (audio and messages)

| ID | Difference | Fork | Mainline 0.17.3 | Effect |
|---|---|---|---|---|
| F1 | `cos~` series | `interpreters/pd2hv/libs/pd/cos~.pd:2-13`: `t = (\|wrap(x) - 0.5\| - 0.25) * 6.28319`, `t - t^3 * 0.166667 + t^5 * 0.00784314` ("-5% to adjust for taylor expansion", :12) | `libs/pd/cos~.pd`: the same front, `... + t^5 * 0.00833333 - t^7 * 0.000198413 + t^9 * 2.75573e-06` | fork max error 6.18e-04 vs `cos(2 pi x)` (67.2 dB), mainline 2.36e-06 (124.6 dB); fork vs mainline 67.2 dB (`EV/kernel_err.txt`). `vcf~` uses `cos~` in both. IR: +1 `__fma~f`, +3 `__mul~f`, +1 `__sub~f`, +2 `__var_k~f` per `cos~` in mainline (Granular_Delay, TralfamadorianDelay, Quad_LFO, PD_Phaser, Roto, quadsine, Fascination_V, Liches_Brew_v1, EggBeater) |
| F2 | `line~` `stop` after the ramp ended | `generators/ir2c/static/HvSignalLine.c:132-136`: `x += m; t = x` always | `HvSignalLine.c:132-138`: `x = (n > 0) ? x + m : t` | the process (`HvSignalLine.h:75-77`, the same in both) keeps adding `m` to `x` after the ramp; a `stop` then jumps the fork's output to the extrapolated `x + m`; mainline holds the target |
| F3 | `tabplay~` | `libs/pd/tabplay~.pd:1-11`: a stub (a `route set stop` and a `__tabread~f` connected by one edge, and a `tabplay~` box inside itself); `HvSignalTabread.h:118-148` `__hv_tabread_stoppable_f` stops only at `head == ~0` | `libs/pd/tabplay~.pd` (range, `stop`, end bang) on `HvSignalTabread.h` `__hv_tabread_stoppable_f` and `HvSignalTabread.c` (`end`, `playing`) | **unknown** whether the fork builds a patch with `tabplay~`; no library patch has one (`EV/obj_census.txt`) |
| F4 | `delwrite~` `clear` | `libs/pd/delwrite~.pd:2` plain `inlet~` | `inlet~ -~>` and a `__switchcase clear` | the fork has no `clear`; IR: +1 `__message`, +1 `__switchcase` per `delwrite~` (e.g. 1927: 12 `delwrite~`, +12 / +12) |
| F5 | `tabwrite~` `clear` | `HvSignalTabwrite.c:27-` (no `clear`) | `HvSignalTabwrite.c:39-41` | as F4 |
| F6 | `pack` symbol | `HvControlPack.c:60` `case HV_MSG_SYMBOL:` falls through (dropped) | `msg_setSymbol(...)` | a symbol into a `pack` slot is lost in the fork |
| F7 | `makenote` list | `libs/pd/makenote.pd:23` left inlet straight to the pitch | `unpack f f f` first | a list into `makenote` |
| F8 | MIDI inputs | `libs/pd/notein.pd` (`route $1` on the raw `__hv_notein` channel, channel outlet as received), `ctlin.pd`, `bendin.pd`, `pgmin.pd`, `touchin.pd` (fork commits e49236a, c685a64) | channel compared as `channel + 1`, channel outlet `max 1` (1-based) | channel argument and channel outlet numbering differ; IR count changes in the MIDI patches (FmDronePoly, FmPerc, FmDroneDelay, Kick_Drum, `_Lich_Polysequencer` (18 `ctlin`), MagusCVTrigger, SlowCollapse, ChiptuneGroovebox) |
| F9 | MIDI outputs, `midiin` / `midiout` | `libs/pd/noteout.pd`, `ctlout.pd`, `bendout.pd`, `pgmout.pd`, `touchout.pd` (`@hv_param` added, b2d3e31), `midiin.pd` / `midiout.pd` (8cf30df) | mainline's versions (channel `% 16`, `midirealtimein`, `polytouch*`) | host MIDI out only; **unknown** whether any byte differs for the library's patches |
| F10 | GUI send / receive names | `interpreters/pd2hv/PdParser.py`: no GUI send / receive wiring | `PdParser.py:264-265, 564-585` (`gui_send` / `gui_recv` for `hsl`, `tgl`, `bng`, `nbx`, ...) | a named GUI box sends / receives only in mainline: Lich_DMTF (+16 `__send`), quadsine (+3 / +3) |
| F11 | `@owl` parameters | `interpreters/pd2hv/pdowl.py:19-64` (min 0, max 1, default `None`; `@owl X a b c`), `PdReceiveObject.py:80-87`, `PdSendObject.py:42-49` (`__extern_type = "param"`), `generators/ir2c/templates/Heavy_NAME.cpp:100` (`None` -> `0.0f`); OwlProgram's wrapper calls `setParameterValue` at init only when a default was given (`Tools/HeavyPatch.tpl.hpp:78-80`, fork commit 548f94c) | `interpreters/pd2hv/PdRaw.py`: `@owl` read as `@raw` (every `owl` in every token, `docs/STATE-ABI.md` "`@owl Bowl` gives raw `Braw`"), default `(max - min) / 2` | the descriptor's default and the initial parameter value; the `owl`-in-a-name rewrite is mainline's only |
| F12 | objects mainline added | none | `expr` / `expr~` (`PdExprObject.py`), `list`, `bang~`, `delread4~`, `threshold~`, `stripnote`, `midirealtimein`, `polytouchin` / `out`, `schmitt`, NAM, the `cyclone` and `else` libraries (`EV/treediff/only_in.txt`) | the fork refuses these patches; owl mode has no reference for them |
| F13 | unattributed IR deltas | - | - | control-rate `__mul_k` -> `__mul` and `__add_k` count changes in 1927, Holdstill, Dustbowl, messydelay, SlowCollapse, 5_oscillator, sawcv8stamp, sawcvstnoamp, and one `__add~f` in Grost (`EV/ir_compare.txt`): cause **unknown** (likely hv2ir's `HeavyGraph.py`, 507 changed lines); measured by the oracle in step S2 |

Packaging only (no effect on the generated audio or messages):

- Python 2.7 vs 3 throughout, and mainline's pydantic IR types (`core/hv2ir/*.py`, `generators/ir2c/*.py`).
- `HvLightPipe.c:28` (`__GNUC__` vs `__GNUC__ && __ARM_ARCH >= 7` for the barrier), `HvMessagePool.h:21-22`
  (mainline adds an `HV_MP_NUM_MESSAGE_LISTS` override), `HvMessage.h:54` (mainline adds `HV_MESSAGE_ON_HEAP`), `HvControlVar.h:27` (a comment),
  `HvSignalBiquad.c:20` (a URL), `HvSignalTabread.h:46-69` (assert casts), `HvSignalTabwrite.h:26` (`-1` vs
  `~(hv_uint32_t)0`, the same bits), `HvSignalPhasor.h:103-104, 129-130` (type pun vs union, the same value),
  `HvUtils.h` MSVC / Windows lines, `HvHeavy.cpp` / `HvHeavy.h` and the `Heavy_NAME.*` templates (API, versions).
- `HvMessage.c`: OwlProgram replaces it (`HeavySource/HvMessage.c`, `msg_ftoa` instead of `%g`): `print` text only.
- The generators other than `c` (`c2owl` exists only in mainline; the fork's OWL wrapper is OwlProgram's
  `Tools/HeavyPatch.tpl.hpp` + `Tools/build_send_receive_constants.py`).
- `libs/pd/poly.pd:515` (`@hv_arg` type `boolean` vs `int`, same value).

## 3. The reference: the fork's native build

### What it is

For a patch, as OwlProgram master's `heavy.mk` does:

1. Copy the patch dir's `*.pd` into a work dir, the main file as `_main.pd`; run
   `python2.7 Tools/hvcc/hvcc.py _main.pd -g c -n owl -p <work> -o <out>`; the C is in `<out>/c/`.
2. Copy OwlProgram's `HeavySource/HvUtils.h` and `HeavySource/HvMessage.c` over it.
3. Compile with OwlProgram's release flags `-O3 -ffast-math -DNDEBUG` (`compile.mk:10`) plus `-DARM_CORTEX`
   (`compile.mk`, so the OWL kernels are taken) and `-DHV_SIMD_NONE` (Cortex-M has no NEON; the harness's hvcc builds
   pass it too, `harness/harness.py` `compile_renderer`), together with OwlProgram's kernel sources: `LibSource/basicmaths.c`,
   `fastpow.c`, `fastlog.c`, CMSIS-DSP `arm_sin_f32.c`, `arm_cos_f32.c` and `sinTable_f32` (`arm_common_tables.c`),
   and a host stub dir: `arm_math.h` (the three CMSIS declarations and `arm_sqrt_f32`), `heap.h` (`pvPortMalloc` /
   `vPortFree` -> `malloc` / `free`, as the operator's native OwlProgram harness does), `message.h` (`ASSERT`, and
   `msg_ftoa` / `msg_itoa` for `HvMessage.c`), and the `_msgLock` flag the `ARM_CORTEX` spinlock reads
   (`HvUtils.h:317-322`).
4. Link with the harness's render driver; before the first block call `fast_log_set_table(fast_log_table, 256)` and
   `fast_pow_set_table(fast_pow_table, 64)` (OwlProgram's fallback, `system_tables.cpp:16, 23`).
5. Drive it exactly as the plib route drives mainline's build (`harness/param_vectors.py` `hvcc_param_ref`: plib's
   events, host parameters, MIDI, the shared adc input), with the host parameter scaling of OwlProgram's wrapper
   (`value * (max - min) + min` every block, `HeavyPatch.tpl.hpp:211-221`).

The stub headers are the project's own (a few declarations); OwlProgram's and CMSIS's sources are read from the mount
at build time and never copied into the tree, as the library corpus is used (`harness/plib/README.md`).

Built in step S1b (`harness/owl/oracle/`, `harness/param_vectors.py` `owl_build`; how to run it:
`harness/owl/README.md` section 4). OwlProgram's `HvUtils.h` and the CMSIS sources compile and link for x86-64 with
the host gcc of the image, for all 70 library patches, with these changes to steps 3-5 (each the least that builds, or
what OwlProgram's build does and the list above left out):

- Stubs beyond the list: CMSIS's sources include `dsp/fast_math_functions.h`, `arm_math_types.h` and
  `arm_common_tables.h`, which pull in CMSIS's compiler headers (ARM inline assembly), so all three are stubs too
  (declarations, `FAST_MATH_TABLE_SIZE` 512); `arm_common_tables.c` is compiled with `-DARM_DSP_CONFIG_TABLES
  -DARM_FAST_ALLOW_TABLES -DARM_TABLE_SIN_F32`, so only `sinTable_f32` is defined. `heap.h` also declares
  `vPortGetSizeBlock` (`basicmaths.c`'s `pvPortRealloc` reads it).
- `message.h` is OwlProgram's own (`LibSource/message.h`: with `NDEBUG`, `ASSERT` is empty), and `msg_ftoa` /
  `msg_itoa` are OwlProgram's `Source/message.cpp`, compiled with a `ProgramVector.h` stub, so the oracle's `print`
  text is the pedal's (two decimals), not a stand-in.
- Flags: OwlProgram's build also passes `-fsingle-precision-constant` (every platform's `ARCH_FLAGS`; it changes
  `basicmaths.c`'s `logf(x) * M_LOG2E` from double to float arithmetic), `-D__unix__` (the Heavy build) and
  `-std=gnu11` / `-std=gnu++17 -fno-rtti -fno-exceptions` (`basicmaths.h` uses `std::clamp`); all are passed. The
  executable is linked without `-ffast-math`: gcc would then link `crtfastmath.o`, which sets x86-64's flush-to-zero
  modes, a choice of the host's start-up code, not of the patch's code.
- Step 5: OwlProgram's wrapper does not pass parameters as messages. Each wrapper parameter (an `@owl` receiver, or a
  `Channel-<X>` receiver that is not a button, as `Tools/build_send_receive_constants.py` lists them) is host state, and
  `processAudio` sends `value * (max - min) + min` to it before EVERY audio block, 32 frames on the OWL2. The driver
  (`owl_main.c`) does the same: a plib event to a parameter sets its position, and each `process <n>` runs as 32-frame
  blocks, each after the parameter sends. Buttons and every other receiver get the event's message, as the wrapper's
  `buttonChanged` / `processMidi` do. The context has the wrapper's pool and queue sizes (4, 1, 0 kB).
- The fork is not deterministic: it names objects with random ids (`core/hv2ir/HeavyLangObject.py`, a
  `random.Random()` seeded by the OS) and orders signal objects through them, so two runs on one patch can schedule a
  delay's read and write differently (Cloud_Delay: one of four unpinned builds is -0.6 dB from the other three; the
  others agree to 139-144 dB). The oracle pins both of the fork's generators (`oracle/py27/sitecustomize.py`): its C,
  and so its render, is then a function of the patch, one fixed draw of what the fork can generate. A pedal build of
  the same patch is another draw.

Measured here on the host (`EV/fork_plib.txt`): the fork (host `python2.7`, Jinja2 2.7.3, enum 0.4.4 as its
`requirements.txt` pins) generates C for 70 of 70 library patches; mainline in the image for 69 of 70
(`EV/main_plib.txt`).

### Fidelity of a native oracle

- The pedal runs arm-none-eabi-gcc's `-O3 -ffast-math` code for Cortex-M4; the oracle runs the host gcc's for x86-64.
  `-ffast-math` lets each compiler reassociate and contract differently (x86-64's baseline has no FMA; Cortex-M4 has
  `vfma.f32`). The size of that gap on a whole patch is **unknown**; step S7 measures it on the device
  (`docs/OWL-PROFILING.md` section 8.2 method, fork build vs pdlang `owl` build).
- The firmware's own tables (section 2.1) are **unknown**; the oracle uses OwlProgram's fallback tables.
- No wasm oracle: the OWL build has no emscripten counterpart. pdlang's wasm32 output in `owl` mode is compared with
  the native oracle and reported, not gated.
- **Unknown** (found in S1b): whether the firmware sets the Cortex-M4's flush-to-zero mode (the oracle runs with
  IEEE subnormals); whether `-flto`, which the pedal build uses and the oracle does not, changes a result; how the
  firmware quantises or smooths a knob before `getParameterValue` returns it (the oracle uses the exact float); and
  whether the pedal's `libowlprg.a` was built with the flags above. The message pool holds 64-bit pointers on the host,
  so a patch near the pedal's 4 kB pool limit can behave differently; none of the 70 failed.
- The fork's output for a patch with an order-sensitive signal graph is a distribution over builds, not one value
  (the pin above): an `owl`-mode match against the pinned draw is a match against one valid fork build.

The draws check (`harness/owl/owl_lab.py draws`, `harness/owl/README.md` section 4) judges a row against more than
the pinned draw: the oracle is rebuilt with draws 1..N (a copy of the pin with `SEED = K`), a `random` / `noise~`
row's pdlang side with each draw's seeds mapped to their boxes, and each draw is compared as the report compares
draw 1; a row is `MATCH (draw K)` when some draw K reaches the report's bar. The report itself still judges draw 1
only, and the draws are never stored. Measured with 12 draws: PD_Phaser MATCH on draws 4, 7 and 11 (142.8 dB; draw 1
3.5), `_LICH_Margot_Chorus` on draws 4 and 7 (audio inf, trace equal; draw 1 20.8 dB and a trace that differs only
in the order of two same-timestamp sends), Liches_Brew_v1 on draws 5, 6 and 7 of 8 (104.5 / 94.7 / 90.9 dB, trace
equal). A row that reaches the bar on no draw (Granular_Delay: best draw 2, 61.7 dB) differs by more than the draw:
there, the flags mode of the same tool rebuilds the oracle with one of OWL_FLAGS dropped or a flag added
(PdSineOscTest: 81.5 dB with `-ffast-math`, 146.8 without it, 144.1 with `-fno-associative-math`).

### Fitting the image (the change step S1a makes)

The image has no Python 2 (`pdlang-ci:c31` is Ubuntu 24.04; `docker run --rm pdlang-ci:c31 which python2.7` finds
none) and does not mount the fork:

- `ci/Dockerfile`: build CPython 2.7.18 from its source tarball (sha256-pinned, like the image's other downloads) into
  `/opt/py27`, and install the fork's pinned requirements (`Jinja2==2.7.3`, its `MarkupSafe`, `enum==0.4.4`) from
  sha256-pinned sdists into it. The fork itself is never baked in.
- `ci/container.sh`: a new input `PDLANG_OWLPROG_SRC`, the host path of an OwlProgram checkout at master b995f4c whose
  `Tools/hvcc` submodule is at 548f94c (on this host `/work/crew/workspace/OwlProgram`), mounted
  read-only at a fixed `C_OWLPROG` (`$WS/OwlProgram`); unset means not mounted, and the `owl` legs say so and stop, as
  `PDLANG_PLIB_SRC` does. The harness checks the two commits (`git -C ... rev-parse`) and names a mismatch.
  The checkout on this host is on a v3 branch: its tracked files (`heavy.mk`, ...) are mainline's, so the harness
  reads OwlProgram's files from `master` (`git show master:<path>`) or the operator points the input at a master
  worktree (operator choice).
- The reference store: a new route kind `owl-param-ref` (beside `param-ref`). Its caller inputs are the plib route's
  (`.pd` closure, events, pin, `cc`, `audio`, `seeds`, the harness code key) plus `fork` = the tree sha256 and commit
  of `$C_OWLPROG/Tools/hvcc` (`refcache.tree_sha`), `owlprog` = the sha256 of each OwlProgram file the build reads
  (`HvUtils.h`, `HvMessage.c`, the kernel sources and tables), the stub dir's sha256 and the compile flags. The
  store's `base` (image ID, mainline tree, `refcache.py`) is unchanged. Built in S1b as `harness/param_vectors.py`
  `owl_inputs` (the stub dir's sha is the tree sha of `harness/owl/oracle/`: stubs, driver and the fork's seed pin).
  Because the fork's random draws are pinned (above), a patch with a `random` / `noise~` is a function of the key
  too, and every build is stored; an entry also holds the fork's `Heavy_owl.cpp`, from which the pdlang side maps its
  seeds on a hit.

## 4. The mode

`-fcompat=owl` = hvcc mode (every rule `-fcompat=hvcc` follows) + the OWL kernels O1-O6 + the fork's differences
O7-O13 + `-ffast-math` on by default (D119). It follows the fork where the fork defines a behaviour; where the fork
lacks a feature (F12) it keeps hvcc mode's behaviour, and those rows have no reference (C5: never refuse a form forever
because the reference lacks it).

### Mode plumbing (files and functions at 9061a474)

- `crates/pdlang-front/src/pdparse.rs`: `CompatMode::Owl`; `CompatMode::parse` accepts `owl`; `follows_pd()` stays
  false for it, so the 121 `follows_pd()` sites take hvcc's rule with no change; a new `follows_hvcc()` (true for
  `Hvcc` and `Owl`) replaces the three `== CompatMode::Hvcc` / `!= CompatMode::Hvcc` tests outside tests
  (`crates/pdlang-control/src/control/desugar.rs:1194`, `crates/pdlang-front/src/pdtree.rs:954`,
  `crates/pdlang-codegen/src/lower/abi.rs:90`). The OWL differences are ONE table, `OWL_KERNELS` (as
  `PDLANG_DEVIATIONS`), queried by `compat.owl("<name>")`, true only in `owl` mode; a lowering site asks it.
- `crates/pdlang-driver/src/driver/opts.rs` `parse_compat` and `crates/pdlang-driver/src/lib.rs` `split_compat`:
  accept `owl`. `-ffast-math`: the user flags `-ffast-math` / `-ffinite-math-only` that a parallel task adds this cycle
  get their default from the mode: on under `-fcompat=owl` unless `-fno-fast-math`; off otherwise. Fast maths is safe
  on hvcc's kernels (`docs/OWL-PROFILING.md` section 2: hvcc mode with fast-math 128 dB from the normal build); it is
  not in the pd modes, which `owl` is not.
- `docs/DESIGN-compat.md` gets an `owl` section and a row per `OWL_KERNELS` entry, as the pdlang-mode deviations have.

### The differences, where each is built, and its bar

Every row is held to C1: the SNR cluster (>= 90 dB, seeds pinned) of pdlang `-fcompat=owl` native against the fork's
native build (section 3), per library row it touches; MIDI / message rows also keep a line-exact trace.

| ID | `OWL_KERNELS` name | What `owl` mode does | Where (9061a474) | Bar |
|---|---|---|---|---|
| O1 | `owl-sin`, `owl-cos` | every `sinf` / `cosf` / `llvm.sin.f32` / `llvm.cos.f32` call the lowering emits becomes a call to `arm_sin_f32` / `arm_cos_f32` | a new `crates/pdlang-codegen/src/lower/owl.rs` `retarget_owl_maths(module)`, called at the end of `lower/build.rs` `build_graph_module_inner` in `owl` mode; it rewrites the calls the helpers in `lower/kernels.rs` (`libm_call_f32`, `unary_f32`, `build_fp_binop_intrinsic`) and `lower/signal.rs:716-720` emit | C1 on every row that reaches it (Karl_bird_generator, Encrypter, Harmonic_Sweep, 1927, Dustbowl, SlowCollapse: sin) |
| O2 | `owl-exp`, `owl-pow`, `owl-log` | `expf` / `llvm.exp.f32` -> `fast_expf`; `powf` / `llvm.pow.f32` -> `fast_powf`; `logf` / `log2f` / `log10f` -> `fast_logf` times hvcc's constant (`__hv_log2_f`'s `1.442695040888963f`, `HvControlUnop.c:40-41`) | `lower/owl.rs`, as O1 (call sites: `lower/eval.rs:262`, `lower/queue_gen.rs:2077, 2252, 2827-2880`, `lower/queue_init.rs:2547`, `lower/sigexpr.rs:573-574`, `lower/signal.rs:716-718`) | C1 (26 rows reach pow) |
| O3 | `owl-sqrt` | `sqrtf` / `llvm.sqrt.f32` where hvcc's C has `hv_sqrt_f` -> `arm_sqrtf` (0 for x < 0 or NaN) | `lower/owl.rs`; sites `lower/eval.rs:1072, 1088, 1106`, `lower/queue_gen.rs:2834`, `lower/sigexpr.rs:519` | C1 (20 rows) |
| O4 | `owl-fma-split` | hvcc's fused `*~` -> `+~` (`Signal::Fma`, one `llvm.fma.f32`, `lower/signal.rs:378`) and `cos~`'s two fused terms become `fmul` + `fadd` with fast-math `contract`, as OwlProgram's `hv_fma_f` `(a*b)+c` under `-ffast-math` (`HeavySource/HvUtils.h:283-284`). Built as a module rewrite, `lower/owl.rs` `split_owl_fma`: every `llvm.fma.f32` an hvcc-mode module holds is an `__hv_fma_f` of hvcc's C (`Signal::Fma`, `cos~`, `osc~`'s series in `kernels::osc_sample` and the signal-rate `osc~`, `czero~` / `czero_rev~`, `vd~`; the module doc lists each). Measured (S4): LLVM does not fuse the pair again on pdlang's thumbv7em target (0 `vfma` in the Jet_Engine and PdSineOscTest owl objects, 13 and 8 before), where `arm-none-eabi-gcc -mcpu=cortex-m4 -O3 -ffast-math` makes `(a*b)+c` one `vfma.f32`; natively pdlang's host-CPU target does fuse it, where the x86-64 oracle does not | `lower/owl.rs` `split_owl_fma`, after `retarget_owl_maths` in `lower/build.rs` | C1 (53 rows have a `__hv_fma_f`) |
| O5 | (none: `-ffast-math`) | fast-math flags on every float operation, `nnan` on min / max included (the parallel task's flag, defaulted by the mode) | the driver flag; `lower/` reads it as that task defines | C1 |
| O6 | `owl-cos5` | `cos~` builds the fork's tree (F1, the fork's `libs/pd/cos~.pd:2-37`): `t - t^3 * 0.166667 + t^5 * 0.00784314`, the last term fused as hvcc's `fma_replacement` fuses it (`*~ 0.00784314`, object 11, has one edge, into `+~` 6), then O4. `vcf~` is not affected: its cosine is the `pd @hv_obj __cos~f` box (`libs/pd/vcf~.pd:54-62`), libm `cosf`, so O1 | `lower/filters.rs` `cos_expansion` (called from `lower/resolve.rs:1941`), a second tree under `compat.owl("owl-cos5")`; `cos_expansion_input` (pd modes only) is untouched | C1 on the 9 `cos~` rows of F1 |
| O7 | `owl-line-stop` | `line~` `stop`: `x = x + m; t = x` whatever `n` (F2) | `lower/queue_gen.rs` `QStmt::LineStop` (:1920) and `lower/rt.rs` `CtlOp::LineStop` (:2177) / `RtOp::Stop` | trace + C1 on probes with a `stop` after a finished ramp (no library row is known to send one) |
| O8 | `owl-midi-in` | **Built** (S5 part 2a). `notein` / `ctlin` / `bendin` / `pgmin` / `touchin` / `midiin` are spliced from the fork's own libs/pd bodies (`interpreters/pd2hv/libs/pd/<class>.pd` at 548f94c, verbatim) in place of hvcc's: the raw `__hv_<x>in` list routed on its channel by `route \$1` (no `+ 1`), an omni `loadbang -> i \$1 -> == 0 -> spigot` path for `\$1` = 0 (so channel 0 with no argument delivers the first value twice, once by each path), the channel outlet as received (no `max 1`), the other values out whatever the channel; `ctlin`'s `\$1` is the controller and `\$2` the channel (0 = any); `midiin`'s port without `+ 1`. A host message shorter than the body's highest `\$k` (3 for notein / ctlin, 2 for bendin / pgmin / touchin) gets no dispatch target (hvcc's C reads past the message's end there, an `hv_assert` only). `polytouchin`, `midirealtimein` (F12) and the outputs (F9) keep hvcc's | `crates/pdlang-control/src/control/libs.rs` `OWL_*`, `params.rs` `midi_lib_in` (called from `queue_libs.rs` `expand_queue`) and `midi_host_min_floats` (called from `build_queue.rs` `bq_host_targets`); the library receive counts of `hvinit.rs` `HVCC_LIB_RECEIVES` are the fork's too (2, 2, 2, 2, 2, 1: one `r` and one `loadbang` each, `midiin` one `r`) | line-exact trace on the `powlm` probes (`harness/testdata/owl-midi/`) and the MIDI rows of F8 |
| O9 | `owl-param` | **Built** (S5 part 1). `@owl` parsed as `pdowl.py` does (no `owl` -> `raw` token rewrite, the name kept as the fork's `owl` attribute; default `None`, reported as 0 and not applied at init; `@owl_min` / `@owl_max` / `@owl_default` / `@owl_param` in the list's fixed order); `@hv_param` without its `type`; the receivers in the fork's getParameterInfo order (a Python 2.7 dict of the sorted keys, `generators/ir2c/ir2c.py:128-131`); the sends with no attributes (`core/hv2ir/HIrSend.py:31-41`); `@raw` and a lone `@owl_param` refused | `crates/pdlang-control/src/control/params.rs` `extern_decl_in`, `parse_pd_owl_args`, `py27_dict_order`, `host_params` (`docs/STATE-ABI.md` "Host parameters", owl mode); the rodata `pdlang_param_info` is built from it unchanged | descriptor equal to the oracle's on every compiled row (51 of 51, section 5 "After step S5 part 1") |
| O10 | `owl-gui-names` | a named GUI box neither sends nor receives (F10) | where pdlang wires GUI send / receive names (`bash ci/where.sh hsl`) | trace + C1 on Lich_DMTF, quadsine |
| O11 | `owl-pack-symbol`, `owl-makenote` | F6, F7 | the control lowering of `pack` / `makenote` | trace on probes |
| O12 | (no change) | `delwrite~` / `tabwrite~` `clear`, `tabplay~`, F12 objects: hvcc mode's behaviour, listed as "no fork reference" | - | report only |
| O13 | (none yet) | F13's unattributed IR deltas: measured in S2; each one that moves audio gets its own row | - | C1 |

Kernels by call, not in IR (O1-O3). The pedal links OwlProgram's `Libraries/libowlprg.a`, which defines every one of
these symbols (`arm-none-eabi-nm`: `T arm_sin_f32`, `arm_cos_f32`, `arm_sqrtf`, `fast_expf`, `fast_powf`, `fast_logf`,
`fast_log2f`), so an `owl` object calling them takes OwlProgram's own code and the firmware's own tables: the same
result as the fork's build, on the device, by construction. A native or wasm `owl` build needs the symbols too: the
harness links OwlProgram's kernel sources (from the mount, as the oracle does) into pdlang's renderer; a user links
OwlProgram. The alternative, IR kernels with the three tables inside the module (inlinable, no link dependency), needs
the tables as data: only the pow table can be regenerated from its formula (0 of 64 entries differ from
`powFastSetTable(6)` with glibc `powf`); the log table (149 of 256 differ from `fill_icsi_log_table(8)`) and CMSIS's
sin table (62 of 513 differ from `(float)sin(2 pi i / 512)`) are decimal literals and would be copied
(`EV/table_regen.txt`): OwlProgram is GPL-3.0, CMSIS-DSP Apache-2.0, and AGENTS.md says not to copy hvcc's
approximations into a kernel. That route is an operator decision, not part of these steps.

## 5. The patch set today

Checked: all 70 library patches with a source file, by `harness/plib/plib_report.py` against mainline native + emcc
with plib's events, trace and descriptor; the latest full report is the Curator's
`.10km/evidence/cycle188-curator-uwlpdbrl/gate-plib-20261116T172201-pdlang-24817.log` (its table copied to
`EV/plib-cycle188-table.txt`).

- mainline hvcc compiles 69 (MelSputter: pd2hv error); the fork compiles 70.
- pdlang hvcc mode: MATCH 42, MATCH-SILENT 8, REFUSED 19, MISMATCH 0 (the 19 are run-time-queue and host-input
  refusals: `notein` / `ctlin` couplings, host parameters beside a signal edge, `tabread~` in a signal sub-patch,
  `snapshot~`, `throw~`, ...).
- So `owl` mode can be checked first on the 50 rows pdlang compiles. Of those, the 25 that reach no OWL table kernel
  and have mainline's IR (`EV/ir_compare.txt` SAME and `EV/kernel_use.txt` `table-kernels=-`: 4_saw, addi_seq,
  Desktop_Sampler, FlynnsFrontier, the six Gate_Logic patches, GlitchyMonoLooper, improved_PD_template,
  `_LICH_2LFO_GATER`, `_LICH_ADSR_envelope`, `_Lich_Dual_sample_and_hold`, `_Lich_Randelope`,
  `_Lich_tuplet_trigger_sequencer`, `_LICH_VCA_and_LFO_vibratto`, modulAtron, MonoLooper, PD_Sampler_Looper_tutorial,
  PdSineOscTest, PD_Sine_Wave_Tutorial, PhaseClocks, Wavefolder) differ from hvcc mode only by fast-math and the fma
  split (modulAtron, `_Lich_Randelope` are among the 19 refused). S1b's measurement below shows that this holds for the
  kernels and fast-math but not for the whole build: the wrapper's parameter handling and the fork's signal order also
  move some of these rows.

### The owl / hvcc gap (measured in S1b)

The owl oracle renders all 70 library patches (`plib_report.py --oracle=owl`, OWL-FAIL 0; a second run is 70 of 70
store hits). The size of the gap between it and mainline hvcc, per patch, with the plib events: the loop's evidence dir
`.10km/evidence/cycle192-worker1-ganykuy4/` (`EV2/`; `gap.txt`, made by `scripts/gap.py`; `gap_summary.txt`, by
`scripts/gap_summary.py`). For the 69 patches both compile there are four native renders: mainline hvcc (`main`), the
oracle (`owl`), the oracle's own C with libm and no fast-math driven by `param_hv_main.c` (`fork`), and the oracle with
every event sent as a message (`msg`). `gap` = SNR(main, owl), split into `hv` = SNR(main, fork) (the fork's hvcc
alone), `kern` = SNR(fork, msg) (OwlProgram's kernels with `-ffast-math`) and `wrap` = SNR(msg, owl) (the wrapper's
per-block parameters). 21 of the 69 draw a `random` / `noise~` stream that differs between mainline and the fork: their
`gap` and `hv` are not a measure of the build; `kern` and `wrap` are (one C).

| Column | rows | inf | >= 90 dB | 60-90 | 20-60 | < 20 dB |
|---|---|---|---|---|---|---|
| gap | 48 non-random | 13 | 8 | 3 | 1 | 23 |
| hv | 48 non-random | 28 | 7 | 3 | 3 | 7 |
| kern | 69 | 20 | 19 | 2 | 7 | 21 |
| wrap | 69 | 53 | 0 | 0 | 0 | 16 |

- Kernels (`kern`): on the 36 rows that reach no OWL table kernel it is >= 60 dB everywhere (19 inf, 15 >= 90,
  2 at 60-90: fast-math and the `(a*b)+c` fma alone). On the 33 rows that reach one (the census `EV/kernel_use.txt`)
  it is < 20 dB on 21, 20-60 on 7, >= 90 on 4 (`_Lich_TanhOD` sqrt 143.7, Flanjoe sqrt 93.2, SlowCollapse 90.5, Grost
  150.3) and inf on Holdstill. The pow rows are the lowest (FmPerc -2.7, Kick_Drum -3.0, complexoscV2 -2.4, FmDroneDelay
  -3.3, FmDronePoly -2.2 dB: `fast_powf` drives their oscillator pitch). So O1-O3 (step S3) is where most of the gap is.
- The wrapper (`wrap`): 16 rows move when every parameter is re-sent before each 32-frame block instead of once per
  event, by -9.4 to 11.7 dB (e.g. Cloud_Delay -0.2, Wavefolder -8.3, PhaseClocks 8.3, Harmonic_Sweep -9.4,
  messydelay -4.7, Flanjoe -1.3): a re-sent value re-triggers what the receiver drives (a `line~` ramp restarts, a
  message box fires again). pdlang's side must be driven the same way in `owl` mode (step S2).
- The fork's hvcc (`hv`, non-random rows): 28 inf and 7 >= 90 dB. Of the 13 below 90 dB, seven are F1's `cos~` rows
  (Quad_LFO 77.8, EggBeater 77.9, Roto 76.8, quadsine 36.6, PD_Phaser 1.2, Granular_Delay -2.3, TralfamadorianDelay
  -1.5), two F8's MIDI rows (FmDroneDelay 52.2, FmDronePoly -4.5), and four have no listed cause
  (`_LICH_Margot_Chorus` 20.3, gamAray 18.6, MonoLooper 12.5, PD_Sampler_Looper_tutorial 9.0). The 67 dB `cos~`
  series alone does not explain the `cos~` rows far below 67 dB: the fork's signal order (which, unpinned, moves
  Cloud_Delay by tens of dB) or F13 is the likely rest, **unknown** until S2 attributes it. The cross-check: the
  `gap` of the 44 non-random rows the plib run reports equals `gap.py`'s, from fresh builds.

### pdlang `-fcompat=owl` against the oracle (measured in S2)

`plib_report.py --oracle=owl --pdlang-mode=owl` (`harness/plib/README.md`): pdlang's side emitted with `-fcompat=owl`
and driven as the oracle drives the fork's build (`harness/owl/pdlang_owl_shim.c`: the wrapper's parameters re-sent
before every 32-frame block, OwlProgram's kernels linked in, the trace in OwlProgram's two-decimal format), with the
oracle's own seeds, each tied to its box where the fork draws it (`owl_seeds`; the three rows S1b left at LIMIT,
ACID_Groovebox, Harmonic_Sweep and `_Lich_tuplet_trigger_sequencer`, are mapped). The run, its table and the scripts:
the loop's evidence dir `.10km/evidence/cycle193-worker2-5739eejw/` (`EV3/`; `owl_table.txt`, by `scripts/table.py`;
the full report `gate-plib-20261117T021450-pdlang-25962.log`). `OWL_KERNELS` is empty and `-fcompat=owl`'s fast maths
is `nnan` on min / max, so every compiled row renders the same as `--pdlang-mode=hvcc` under the same drive
(`gate-plib-20261117T021927-pdlang-31338.log`). Summary: 70 rows, OWL-FAIL 0, REFUSED 19 (hvcc mode's 19), LIMIT 0,
MATCH 8 (4_saw, Cloud_Delay, PD_Sine_Wave_Tutorial, GlitchyMonoLooper, improved_PD_template, Desktop_Sampler, Flanjoe,
messydelay), MISMATCH 43.

| Rows | compiled | `aN` >= 90 dB or inf | 60-90 | < 60 | trace equal | descriptor equal |
|---|---|---|---|---|---|---|
| kernel-free (section 5 list) | 23 | 20 | 1 | 2 | 23 | 7 |
| reach a table kernel | 20 | 2 | 0 | 18 | 19 | 16 |
| neither (the fork's IR or `cos~` differs) | 8 | 4 | 1 | 3 | 6 | 5 |

The kernel-free rows (`aN` = SNR of pdlang's native render against the oracle's):

- \>= 90 dB or inf (20): 4_saw 136.7, addi_seq inf, Desktop_Sampler inf, FlynnsFrontier 140.2, the six Gate_Logic
  patches inf (silent, trace equal), GlitchyMonoLooper inf, improved_PD_template inf, `_LICH_2LFO_GATER` 147.2,
  `_LICH_ADSR_envelope` inf, `_Lich_Dual_sample_and_hold` inf (silent), `_Lich_tuplet_trigger_sequencer` inf (ten
  `random 100` and two `noise~`: the seed mapping), `_LICH_VCA_and_LFO_vibratto` 152.6, PD_Sine_Wave_Tutorial 142.8,
  PhaseClocks 132.4, Wavefolder inf. The last two were S1b's `wrap` rows (8.3 and -8.3 dB against mainline): the
  drive closes them.
- PdSineOscTest 81.5 dB: OwlProgram's build flags. S1b's `kern` = 81.5 and `hv` = 145.8: the fork's C with libm and
  no fast maths equals mainline; compiled with `-O3 -ffast-math` and `hv_fma_f` = `(a*b)+c` (8 `__hv_fma_f`, no table
  kernel) it moves by 81.5 dB; pdlang's `owl` mode still fuses (`llvm.fma`). Step S4's O4.
- MonoLooper 12.8 dB, PD_Sampler_Looper_tutorial 9.5 dB: signal order. Both write a `table` with `tabwrite~` and read
  it with `tabread4~` in the same block; the pinned fork schedules the read before the write, mainline (and pdlang)
  the write before the read (`EV3/looper_order.txt`: the `__hv_tabwrite_stoppable_f` / `__hv_tabread_if` order in
  each process loop). The IR is the same (`EV/ir_compare.txt` SAME); S1b's `hv` 12.5 / 9.0 is this order. An `owl`-mode
  rule would follow one draw of the fork's id-dependent order (section 3, "The fork is not deterministic"), so no
  O-row is proposed; the rows stay listed.
- REFUSED: modulAtron, `_Lich_Randelope` (hvcc mode's refusals).

The trace (`natH`) is equal on all 23 kernel-free rows. The descriptor (`descN`) differed on 16 of them: F11 / O9 (the
fork's `@owl` descriptor: its own order, no `raw` name, default 0 where pdlang reported the mid-range); O9 makes it
equal on every compiled row ("After step S5 part 1" below).

The rows that reach a table kernel (O1-O3 unbuilt: expected low until they are), `aN` in dB: 5_oscillator 11.2,
ACID_Groovebox 58.0, FmPerc -2.7, Fascination_I 12.2, `_Lich_Melsputter` 2.6, Fascination_III 4.8, Fascination_IV 0.4,
FmDroneDelay -3.2, Kick_Drum -3.0, Fascination_V 15.0, `_Lich_TanhOD_Hyperbolic_Tangent_Overdive` 143.7 (sqrt only),
Encrypter 36.8, Harmonic_Sweep -2.9, Liches_Brew_v1 -0.6, grstlzr 22.6, sawcv8stamp 15.7, sawcvstnoamp 14.3,
Filtremolo 21.7, Jet_Engine 8.1, Flanjoe 99.0 (sqrt only). The other compiled rows: Cloud_Delay 138.1, messydelay
192.9, Lich_DMTF 134.6, MagusCVTrigger inf (silent); Roto 76.8 and PD_Phaser 3.5 (F1, `cos~`), Granular_Delay -2.3
(F1), `_LICH_Margot_Chorus` 20.8 (trace and descriptor differ too; cause **unknown**). F13's IR deltas: messydelay's
moves nothing (192.9 dB); the other compiled F13 rows (5_oscillator, sawcv8stamp, sawcvstnoamp) reach `pow`, so their
deltas cannot be told from the kernel until O2 is built; 1927, Holdstill, Dustbowl, SlowCollapse and Grost are refused.

### After step S4 (O4, O6 and `bp~`'s `pow 2`)

The same report on the S4 tree, against the S3 rows (O1-O3 in): the loop's evidence dir
`.10km/evidence/cycle194-worker1-0ubj8sa7/` (`EV4/`; `gate-plib-20261117T041119-pdlang-5227.log`, compared by the
cycle 193 Curator's `owl_rows_cmp.py` in `owl_rows_cmp.out`). Three rows move: Roto 76.8 -> 151.5 dB (MATCH: the
fork's 5th-order `cos~`), Liches_Brew_v1 30.1 -> 61.9, Fascination_V 78.2 -> 78.1; no MATCH row leaves MATCH.
Still below 90 dB among the rows S4 was expected to move:

- PdSineOscTest 81.5 (8 `__hv_fma_f`, unmoved): not the fma. With the split's `contract` flag removed (an experiment,
  `EV4/experiment-no-contract.diff`, `experiment-no-contract-plib.log`) it stays 81.5, so the rest of S1b's `kern`
  81.5 is GCC's `-O3 -ffast-math` on the other operations of the fork's C (named, not measured: O5).
- PD_Phaser 3.5, Granular_Delay -2.3 (`cos~` rows, unmoved): the 5th-order series is not what separates them;
  **unknown** (the fork's signal order is the likely cause, as for MonoLooper).
- Jet_Engine 87.8 (`bp~`, unmoved): its thumbv7em object now calls `fast_powf` (`EV4/arm_kernels.log`), but the
  native render does not move, with or without `contract`; **unknown** (a `noise~` row: the seed mapping is one
  candidate).

The native render targets the oracle's CPU. The oracle's C is built by GCC with `OWL_FLAGS` and no `-march`, for the
x86-64 baseline, which has no FMA, so it computes `(a*b)+c` with two roundings. pdlang's native target was the host
CPU, which has an FMA, so LLVM fused each `contract` pair again and the fma split measured nothing natively. The owl
report now emits pdlang's side with `render-emit-ctx -march=x86-64` (`param_vectors.pdlang_owl_build`; the driver's
`-march=<cpu>`, docs/CLI.md). The IR keeps `contract`. On a fused `*~` -> `+~` probe the owl object holds 5 FMA
instructions with the host CPU and 0 with `-march=x86-64` (the loop's evidence dir
`.10km/evidence/cycle195-worker2-p8v0rz1o/`, `fma_objdump.out`). The report on that tree, against the S4 rows
(`plib-owl-march.log`, `owl_rows_cmp.out`), measures what the no-`contract` experiment measured: FmPerc
83.1 -> 112.0 (now MATCH), sawcv8stamp 58.8 -> 102.2 (MATCH), sawcvstnoamp 56.3 -> 104.1 (MATCH), Liches_Brew_v1
61.9 -> 98.9 and Fascination_I 114.3 -> 129.7. No MATCH row leaves MATCH, and no other row moves by more than 1.2 dB.
grstlzr falls 139.9 -> 129.8 (still MATCH). The CPU is the only difference between the two runs, so the cause is
the two roundings, now the same as the oracle's. That the fused render was closer leaves another difference between
the two sides that the fusing happened to offset: GCC's `-O3 -ffast-math` reassociation of the fork's C is one
candidate (named, not measured). On the device the order is the other way: LLVM does not fuse the pair for
thumbv7em (`EV4/arm_fma_count.out`: 0 fused instructions in Jet_Engine and PdSineOscTest, 13 and 8 with
`llvm.fma`), while OwlProgram's GCC does (`EV4/gcc_fma_probe.out`: `vfma.f32`). Which of the two `owl` mode should
follow on the device is open.

### After step S5 part 1 (O9, the `@owl` descriptor)

The same report on the O9 tree, against the S4 rows: the loop's evidence dir
`.10km/evidence/cycle195-worker1-g0kn7mbt/` (`plib_owl_branch.log`, compared in `owl_rows_cmp.txt`; both sides of
every descriptor compare, before and after, in `desc_base/` and `desc_branch/`). The 23 rows with `descN=DIFF` had
three causes, all the fork's descriptor: the order (ir2c's `filter_extern` rebuilds the sorted receiver dict as a
Python 2 dict, so getParameterInfo lists the receivers in that dict's iteration order, not sorted), the `raw` name
(the fork records `owl`, the oracle's `raw` column is empty) and the default (`None`, reported as 0); on the out
entries a fourth, the fork's IR send carries no attributes (0 / 0 / 0). With O9 every compiled row has `descN=MATCH`
(51 of 51), and 18 rows move to MATCH or MATCH-SILENT with their `aN` unchanged: 5_oscillator, FlynnsFrontier, the six
Gate_Logic patches, Lich_DMTF, PhaseClocks, Wavefolder, `_LICH_2LFO_GATER`, `_LICH_ADSR_envelope`,
`_LICH_VCA_and_LFO_vibratto`, `_Lich_Dual_sample_and_hold`, `_Lich_TanhOD_Hyperbolic_Tangent_Overdive`,
`_Lich_tuplet_trigger_sequencer`, addi_seq. No row leaves MATCH and no `aN` moves. The five other rows of the 23 stay
MISMATCH on their trace or render only: `_LICH_Margot_Chorus` (trace, 20.8 dB), `_Lich_Melsputter` (42.1 dB),
Liches_Brew_v1 (trace, 61.9 dB), PdSineOscTest (81.5 dB, O5), MagusCVTrigger (trace; a MIDI row, O8 the likely cause, not measured). Summary: MATCH 28,
MATCH-SILENT 7, REFUSED 19, MISMATCH 16.

### After step S5 part 2a (O8, the MIDI inputs)

The probes first. Twelve `powlm` probes (`harness/testdata/owl-midi/`, written by its `gen_probes.py`): each of
`notein`, `ctlin`, `bendin`, `pgmin`, `touchin` with no argument and with a channel argument (`ctlin` also with a
controller alone), and `midiin`, each Pd outlet into a `print`, driven with host messages on channels 0, 1, 2 and
others. Checked with `plib_report.py --corpus harness/testdata/owl-midi --oracle=owl --pdlang-mode=owl`
(`harness/owl/README.md` section 4, "A probe against the oracle"): on the O8 tree all 12 are line-exact against the
oracle (MATCH-SILENT, `natH=MATCH`); on the tree before, all 12 differ (`natH=DIFF`). The traces show the fork's
rules: `notein` with no argument prints the pitch twice for channel 0 (the `route 0` path and the omni path),
`notein 1` prints the velocity of every note whatever its channel and the pitch only for channel 1, the channel outlet
is the channel as sent. hvcc mode on the same probes is line-exact against mainline hvcc (`--oracle=hvcc`). The
oracle's and mainline's traces are the goldens of the unit test `control/midiin_owl_tests.rs`
`probes_match_the_owl_oracle_and_hvcc`.

Then the owl report on the O8 tree against the S5 part 1 rows (the cycle 195 Curator's `owl_report_rows.txt`): the
loop repo's `evidence/cycle196/w1/` (`plib_owl_branch.log`, `owl_rows_cmp.out`). Two rows
move: MagusCVTrigger MISMATCH -> MATCH-SILENT (its trace was the `notein` rules), FmDroneDelay 49.3 -> 49.4 dB. FmPerc
(112.0) and Kick_Drum (158.4) stay MATCH; no MATCH row leaves MATCH, no `aN` falls, and `descN=MATCH` on all 51
compiled rows. Summary: MATCH 31, MATCH-SILENT 8, REFUSED 19, MISMATCH 12. The two MIDI rows still MISMATCH:

- `_Lich_Melsputter` 42.1 dB (trace equal): not the MIDI inputs. Its twelve `ctlin <cc>` never see their controller
  under plib's events (cc 1 and 7); with every MIDI line removed from its events the row is still 42.1 dB
  (`nomidi_owl.log`, `nomidi_corpus.sh`). Cause **unknown**.
- FmDroneDelay 49.4 dB (trace equal): the fork's signal order, as MonoLooper's. Its `delwrite~ pippo` and two
  `vd~ pippo` run in the order read, write, read in mainline's process loop (and so in pdlang's) and read, read, write
  in the fork's (`fmdronedelay_order.txt`: the `__hv_tabread_if` / `__hv_tabwrite_f` calls of each `Heavy_*.cpp`), so
  the second tap is one 32-frame block apart; named from the generated C, not measured by a variant. Without notes the
  patch is silent, so the MIDI inputs cannot be separated from it by the events alone.

Not followed: the `$0` cost of the fork's MIDI bodies (pd2hv's `graph_from_file` calls per instance,
`crates/pdlang-front/src/pdtree.rs` `HVCC_LIB_COST`, mainline's counts) may differ, which would renumber the `$0` of
abstractions that follow a MIDI object in owl mode; a name built from `$0` is still matched consistently, so only a
printed or host-addressed `$0` name could show it (**unknown**, not measured).

### Attribution of the remaining MISMATCH rows

Eight MISMATCH rows had no measured cause: Granular_Delay -2.3, PD_Phaser 3.5, Jet_Engine 87.8, `_LICH_Margot_Chorus`
20.8 (trace differs), Liches_Brew_v1 98.9 (trace differs), Fascination_III 37.4, Fascination_V 78.1, PdSineOscTest
81.5 dB. Each is now measured; `EV/` below is the loop repo's `evidence/cycle196/w3/` (`RESULTS.md` lists every run).
The experiments rebuild one side at a time from a report run's work dirs (`EV/scripts/lab.py`, which reproduces each
row's `aN`) and write nothing to the reference store. Two causes explain all eight:

- **The fork's build draw.** `order_signal_objects` (the fork's `core/hv2ir/HeavyGraph.py:736-746`) walks the graph's
  `objs` dict, which is keyed by the objects' random ids (`HeavyGraph.py:45`; `HeavyLangObject.py:29, 41`). Under
  Python 2.7 a dict iterates in the order of its keys' hashes, so the process loop's order depends on the ids.
  Mainline runs the same code under Python 3, where a dict keeps insertion order. The oracle's pin (`SEED = 1`) is one
  draw. The same pin with other seeds (`EV/scripts/py27_env/`; seed 1 reproduces the oracle bit for bit) gives the
  same process-loop calls in other orders (`EV/draw_order.txt`). Some draw of at most 12 matches pdlang
  (`EV/draws_nonrandom.log`, `draws_random.log`):
  - PD_Phaser: 142.8 dB on draws 4, 7 and 11. The order is the delay's write and read.
  - `_LICH_Margot_Chorus`: audio inf and trace equal on draws 4 and 7. Its two `snapshot~` send `CV_OUT_1` and
    `CV_OUT_2` at the same timestamp, in the process loop's order (`EV/traces.log`).
  - Fascination_III: 127-130 dB on 5 of 8 draws.
  - Fascination_V: 117-125 dB on 3 of 8 draws.
  - Granular_Delay: 61.7 dB on draw 2.
  - Liches_Brew_v1: on draw 5, the trace is equal and the audio 104.5 dB.

  The random rows are rebuilt with each draw's seeds, mapped to their boxes. OwlProgram draws the ids from the OS, so
  each pedal build is another draw: owl mode does not follow the oracle's draw (section 3). Pinning `HeavyGraph.objs`
  to insertion order (mainline's order) fixes PD_Phaser, Fascination_V and Margot's audio, but not Fascination_III or
  Margot's trace (`EV/draws_insertion_order.log`): other dicts keyed by id order the graph too.
- **GCC's `-fassociative-math` on the fork's C.** The oracle's patch C was rebuilt under each of `-ffast-math`'s
  sub-flags, with the kernels kept at `OWL_FLAGS` (`EV/flags.log`). Only `-fassociative-math` moves a render.
  Without it, PdSineOscTest is 146.8 dB, Jet_Engine 153.5 dB and Liches_Brew_v1 inf; Granular_Delay's draw 2 is inf
  (`EV/drawflags_granular.log`). One rewrite is located:
  - In both rows, GCC computes the phasor step `(int)((x * k) * f2sc)` as `(int)((x * f2sc) * k)`. The state loads
    (`f2sc` and a var read) go first, then the computed signal, then the constant.
  - With that order written into the fork's C and `-fno-associative-math`, PdSineOscTest is 143.2 dB and Jet_Engine
    110.6 dB (`EV/pdsineosctest-hand.diff`, `jet_engine-hand.diff`).
  - PdSineOscTest also needs GCC's form of `osc~`'s series, `t + t3 * (t2 * k5 - k3)`, and its regrouping of the sum
    of the three oscillators. With these, it is bit-exact.

  LLVM's `reassoc` does not land on GCC's rewrites. With `reassoc nsz` on every FP instruction (an experiment,
  `EV/plib_fmf_reassoc_nsz.cmp.txt`), no MATCH row is lost and Liches_Brew_v1 rises to 118.2 dB. But 16 rows fall
  (Kick_Drum 158.4 -> 115.9, sawcv8stamp 102.2 -> 95.0), and PdSineOscTest and Jet_Engine do not move.

Proposed: an O-row `owl-step-order` for the located rewrite (`lower/eval.rs` `eval_node`, the hvcc `Signal::OscSig`
and `Signal::PhasorSig` arms: a `*~` input's product as GCC orders it), and in the harness, not the mode, a check
against further draws for the rows the order moves. The remaining GCC rewrites are optimiser choices, not fork
behaviour, and get no rule.

## 6. Build steps

Each step is one Worker task (about 100-150 tool calls), checked by the named check, in this order. S1a-S2 need no
compiler change; S3-S6 each change `src/` / `crates/` and keep hvcc mode's IR unchanged (`harness/irdiff_mode.sh hvcc`).

| Step | Work | Check |
|---|---|---|
| S1a | Image: Python 2.7.18 + the fork's pinned requirements in `ci/Dockerfile`; `PDLANG_OWLPROG_SRC` / `C_OWLPROG` in `ci/container.sh` and `ci/README.md` "Inputs"; `harness/owl/fork_ref.sh <patch.pd> <out>` (section 3 steps 1-2, commit check) | inside the image, the fork generates C for 70 of 70 library patches (as `EV/fork_plib.txt`); an unmounted input stops with its note; `quick` passes |
| S1b | **Done** (cycle 192). The oracle: the stub dir `harness/owl/oracle/`, the native compile (section 3 steps 3-4), the `owl-param-ref` route and its reference-store key in `harness/param_vectors.py`, `harness/plib/plib_report.py --oracle=owl` | the oracle renders all 70 library patches (a second run is all store hits); `harness/test_plib.py` `OwlKey` (the key moves with the fork tree, an OwlProgram file, the stub dir, a flag, and nothing else); the gap per patch: section 5. What S2's check needs from it: pdlang's side driven as the oracle is (the wrapper's per-32-frame parameter sends, in `harness/pdlang_param_shim.c` or a new shim: 16 rows move with it), the fork's `cRandom_init` order mapped to the patch's boxes (`plib_seeds` fails on 3 rows), the trace compared as text with OwlProgram's two-decimal `msg_ftoa`, and F13 / the `cos~` rows of section 5 attributed |
| S2 | **Done**. Mode plumbing (section 4): `CompatMode::Owl`, `follows_hvcc()`, `OWL_KERNELS` (empty), the driver, `-ffast-math` default on; the check: `plib_report.py --oracle=owl --pdlang-mode=owl`, pdlang driven as the oracle (`harness/owl/pdlang_owl_shim.c`), seeds mapped where the fork draws them (`harness/owl/fork_seeds.py`, `owl_seeds`) | measured (section 5, "pdlang `-fcompat=owl` against the oracle"): 20 of the 23 kernel-free rows pdlang compiles >= 90 dB, the three falls named (PdSineOscTest: O4, step S4; MonoLooper, PD_Sampler_Looper_tutorial: the fork's signal order). Left: F13's deltas on 5_oscillator / sawcv8stamp / sawcvstnoamp until O2 is built; `_LICH_Margot_Chorus` unattributed; the descriptor rows (S5) |
| S3 | O1-O3: `lower/owl.rs` `retarget_owl_maths`; the harness links OwlProgram's kernel sources into pdlang's renderer; thumbv7em link with `libowlprg.a`. **Part 1 done**: `OWL_KERNELS` lists `owl-sin` .. `owl-sqrt`; `retarget_owl_maths` renames every call the lowering emits (`sinf` / `llvm.sin.f32` -> `arm_sin_f32` ... ; `log2f` / `log10f` -> hvcc's constant times `fast_logf`) before the mid-end runs, the kernels declared `nounwind willreturn nofree nosync` with `memory(none)` (CMSIS) / `memory(read)` (the table kernels); hvcc-mode IR unchanged; of the 34 rows of `EV/kernel_use.txt`, the 20 pdlang compiles in owl mode have every kernel symbol they call undefined and defined (`T`) in `libowlprg.a`. The harness link of OwlProgram's kernel sources is built (`param_vectors.pdlang_owl_build`, step S2). Measured and left (part 2): the `owl` report rows that reach a kernel, measured with the kernels in; `bp~`'s `pow 2` is emitted as `r * r` (`lower/filters.rs` `bp_coeffs_ir`), not `fast_powf` (S4 builds it); values the static loadbang schedule computes at compile time take Rust's maths, not the kernels; at `-O2` an owl module loses what LLVM knows of libm (constant folding, the sqrt guard's `s != 0`, `nnan` spread, loop vectorisation of an intrinsic) | unit tests (each libm name rewritten, nothing else); the `owl` report rows that reach a table kernel reach >= 90 dB; an ARM link resolves every kernel symbol |
| S4 | O4 and O6: the fma split and the fork's 5th-order `cos~`. **Done**: `OWL_KERNELS` adds `owl-fma-split` and `owl-cos5`; `lower/owl.rs` `split_owl_fma` makes every `llvm.fma.f32` `fmul contract` + `fadd contract`; `filters::cos_expansion` builds the fork's tree under `owl-cos5`; `bp~`'s `pow 2` is `llvm.pow.f32(r, 2.0)` under `owl-pow` (`filters::bp_coeffs_ir`), so `fast_powf`. Measured: unit tests (`lower/owl/fma_cos5_tests.rs`); hvcc-mode IR unchanged (6678 of 6678 comparisons identical); the `owl` report (section 5, "After step S4"): Roto 76.8 -> 151.5 dB, no MATCH row lost; Jet_Engine's thumbv7em object calls `fast_powf`, of the 20 kernel rows it compiles, the 19 that call a kernel have each one defined in `libowlprg.a` (`_Lich_TanhOD` calls none, as in S3). Left: whether O4 keeps `contract` (natively LLVM re-fuses on the host, on thumbv7em it does not and GCC does); PdSineOscTest (O5), PD_Phaser, Granular_Delay, Jet_Engine below 90 dB | the 9 `cos~` rows and the 53 fma rows >= 90 dB in the `owl` report; unit test of the series constants |
| S5 | O7-O11: `line~` stop, MIDI channel rules, `@owl` descriptor, GUI names, `pack` / `makenote`. **Part 1 done** (O9, the `@owl` descriptor): `OWL_KERNELS` adds `owl-param`. Measured: unit tests (`control/host_param_owl_tests.rs`, `lower/host_param_tests.rs` `param_info_in_owl_mode`; hvcc mode's tests unchanged); hvcc-mode IR unchanged (6754 of 6754 comparisons identical); the `owl` report (section 5, "After step S5 part 1"): `descN=MATCH` on all 51 compiled rows (28 before), 18 rows to MATCH / MATCH-SILENT, no `aN` moved. **Part 2a done** (O8, the MIDI inputs): `OWL_KERNELS` adds `owl-midi-in`; the fork's six MIDI input bodies spliced verbatim, no host target for a message shorter than their `\$k`. Measured: unit tests (`control/midiin_owl_tests.rs`; hvcc mode's MIDI tests unchanged); hvcc-mode IR unchanged (6790 of 6790 comparisons identical); 12 `powlm` probes line-exact against the oracle (12 of 12 differ before); the `owl` report (section 5, "After step S5 part 2a"): MagusCVTrigger to MATCH-SILENT, FmPerc and Kick_Drum stay MATCH, `_Lich_Melsputter` (not MIDI: unchanged without MIDI events) and FmDroneDelay (the fork's delay order) stay MISMATCH. Left: O7, O10, O11 | probes per rule (line-exact traces against the oracle, a probe corpus per rule, e.g. `harness/testdata/owl-midi/`), descriptor equality on every `@owl` row |
| S6 | `owl-gate`: the passing rows pinned (`harness/plib/gate-patches-owl.txt`), the leg in `ci/run.sh full`, `docs/DESIGN-compat.md` `owl` rows, `docs/CLI.md` / `docs/USER-GUIDE.md` | the gate passes and fails on a planted fall (mutation check, as `plib-gate`) |
| S7 | Device (operator, D6): fork build (OwlProgram master) vs pdlang `owl` build of the same patches on the pedal, `docs/OWL-PROFILING.md` section 8.2 method; whether the firmware provides its own log / pow tables | median 50 ms-window SNR at the 16-bit transport floor on the timecoded tests; cycles/sample in `docs/BENCH.md` |

Open questions for the operator, none blocking S1a-S4: which OwlProgram checkout `PDLANG_OWLPROG_SRC` names (this
host's is on a v3 branch); whether IR kernels with copied tables are wanted later (section 4, last paragraph);
whether `owl` mode should follow the fork's lacks (F6, F10: dropped symbols, silent GUI names) or keep hvcc mode's
(this design follows the fork, O10-O11, because DEL6 asks for the fork's output).
