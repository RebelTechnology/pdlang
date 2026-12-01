# pdlang design: the OWL target (the device flags)

> **There is no OWL compatibility mode.** pdlang once had `-fcompat=owl`, hvcc mode plus the behaviour of
> OwlProgram's hvcc fork; it is removed, and `-fcompat=owl` is now a usage error whose note names its replacement.
> OwlProgram's `feature/pdlang` branch builds with mainline hvcc 0.17.3, so there is no fork to follow. The OWL
> build is `pdlang` (or `hvcc`) mode with the device flags:
>
> `pdlang -c -fcompat=pdlang --target=thumbv7em-none-eabihf -fmath=host -fprecision=single -ffast-math patch.pd`
>
> - **`-fmath=host`**: the object calls the host maths imports (`pdlang_expf`, `pdlang_logf`, `pdlang_powf`,
>   `pdlang_sinf`, `pdlang_cosf`, ...) in place of inline libm / LLVM intrinsics; the OWL wrapper maps them to
>   OwlProgram's kernels with the tables the firmware provides ("Maths on the device" below). pdlang embeds no table.
> - **`-fprecision=single`**: binary32 where vanilla Pd computes in double, in the pd modes (hvcc mode is binary32
>   already), so the Cortex-M4F issues no soft-double calls for the moved kernels (DESIGN-inexact.md section 5).
> - **`-ffast-math`**: in hvcc mode, `nnan` on max / min so FPv4-SP computes them inline (CLI.md); the pd modes
>   ignore it.
>
> Both inexact flags are judged by tolerance (DESIGN-inexact.md), the default build by the exact gates. What follows
> is the device's maths: section 2.1 measures OwlProgram's kernels against libm, the spec of what the OWL wrapper's
> map produces under `-fmath=host`.

## Maths on the device

The OWL build gets its maths from the host: `pdlang -c --target=thumbv7em-none-eabihf -fcompat=pdlang|hvcc -fmath=host`
(CLI.md `-fmath=`; the contract is USER-GUIDE.md "Maths from the host" and STATE-ABI.md "Maths imports"). The object then
leaves `pdlang_<libm name>` undefined for each transcendental function it uses (hvcc mode: `pdlang_expf`, `pdlang_logf`,
`pdlang_powf`, `pdlang_sinf`, ...; the pd modes also the double `pdlang_exp`, `pdlang_log`, `pdlang_pow` of `mtof~`,
`ftom~`, `dbtorms~` and the control maths, or their float forms with `-fprecision=single`), and the OWL wrapper,
OwlProgram branch `feature/pdlang` `PdlangSource/PdlangPatch.cpp`, maps them to OwlProgram's kernels: `pdlang_expf` ->
`fast_expf`, `pdlang_powf` -> `fast_powf`, `pdlang_logf` -> `fast_logf`, `pdlang_sinf` / `pdlang_cosf` ->
`arm_sin_f32` / `arm_cos_f32` (section 2.1's table; a double import through the float kernel, or libm, as the wrapper
chooses), whose tables the firmware provides at run time. pdlang embeds no table. At `feature/pdlang` 7b2f97c the
wrapper has no such map yet (it defines the ABI's weak entry points and the EHABI stubs only), so an `-fmath=host`
object does not link there until it does. The undefined symbols of the six operator rows (mtof~, ftom~, dbtorms~,
`expr~ pow`, `expr~ sin`, exp~, in pdlang and hvcc mode) are the imports and no libm name; without the flag they are
libm's. Because the device's kernels are not libm, such a build is checked with tolerances, not bit-exactly
(DESIGN-inexact.md); with the libm map (`examples/host-c/hostmath_libm.c`) it is the default build's output exactly
(the `-fmathhost` rows of `tests/cases/hostmath.mk`).

Every claim below is measured or cited; what is not known is marked **unknown**. The runs and scripts are in the loop's
evidence dir `.10km/evidence/cycle190-worker3-fr5xfodc/` (cited as `EV/`; `EV/README.md` lists each file).
**OwlProgram** below is RebelTechnology/OwlProgram master b995f4c, read with `git show master:<path>`; the OWL patch
library is `$PDLANG_PLIB_SRC` (70 patches with a source file, `harness/plib/main-files.txt`).

## 2. The OWL's maths kernels

### 2.1 Maths kernels (OwlProgram's `ARM_CORTEX` build)

hvcc's generated C calls its maths through the `hv_*_f` macros (`generators/ir2c/static/HvMath.h`; e.g. `__hv_sin_f`
`*bOut = hv_sin_f(bIn)`, `__hv_log2_f` `1.442695040888963f * hv_log_f(bIn)`, `__hv_rsqrt_f` `1.0f/hv_sqrt_f(bIn)`,
`__hv_fma_f` `hv_fma_f(...)`), and so do the control objects (`HvControlUnop.c`, `HvControlBinop.c`), `env~`
(`HvSignalEnvelope.c`, `hv_log_f`) and the biquad coefficients (`HvSignalBiquad.c`, `hv_sqrt_f`). hvcc's own
`HvUtils.h` maps them to libm. OwlProgram replaces that file (`heavy.mk` on master: `cp -f $(HEAVYSRC)/HvUtils.h
$(HEAVYSRC)/HvMessage.c $(BUILD)/Source`); its `HeavySource/HvUtils.h` (`EV/owlprogram-master-HvUtils.h`) under
`ARM_CORTEX` (set by `compile.mk`, `CPPFLAGS += -DARM_CORTEX`) has:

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
firmware) provides its own tables and at which precision; OpenWare is not on this host. DESIGN-compat.md "Inexact
build flags" measures the six operator rows on both table sizes (`harness/inexact/owl_hostmath.c`).

Which library patches reach these kernels (`EV/kernel_use.txt`, from the C that OwlProgram master's hvcc fork generates for the library): 34 of 70
reach at least one of sin / cos / exp / pow / log / sqrt (pow 26 patches, sqrt 20, cos 16, exp 9, log 8, sin 6); 53
have a `__hv_fma_f`, 54 a min / max.

The pedal measurements (cycles per sample, the 16-bit transport's SNR) are `docs/OWL-PROFILING.md`'s.
