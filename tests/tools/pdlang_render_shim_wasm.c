/*
 * pdlang Slice-0 WASM render shim (NON-DSP glue only; the DSP hot loop is
 * pdlang's emitted LLVM IR in `pdlang_render`, in the linked wasm object).
 *
 * This is the wasm analogue of tests/tools/pdlang_render_shim.c. It does only buffer
 * allocation + the f32 write to stdout -- no signal processing. Geometry matches
 * render_driver.c / the native shim exactly: for each block,
 * [blockSize L samples][blockSize R samples], repeated numBlocks; total =
 * 2*blockSize*numBlocks float32.
 *
 * It is compiled for wasm32-wasi (via wasi-sdk clang -- glue ONLY, exactly like
 * the native shim is C glue) and linked against pdlang's OWN wasm object. The
 * geometry params are compiled in (test-osc.pd: sr=48000, bs=480, nblk=100 =>
 * 96000 samples/channel, 384000 bytes) to keep the WASI entry argument-free; the
 * host captures stdout. Writing to stdout (fd 1) avoids needing a preopened dir.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

/* Defined by pdlang's emitted wasm object (real LLVM IR). */
extern void pdlang_render(float *out, double sr, int blockSize, int numBlocks);

/* The print hook a module with a `print` op imports
 * (docs/STATE-ABI.md "Control output"; ctx = NULL on this ABI). Writes ONE
 * diagnostic line per call to STDERR -- NEVER stdout: this shim's stdout IS the
 * audio stream. Compiled ONLY with -DPDLANG_PRINT_HOOK (tests/tools/sweep.py passes
 * it): fprintf pulls wasi-libc's vfprintf into the module (measured: the CI's
 * linked pdlang_render.wasm grows 109820 -> 150816 bytes), so the CI link
 * (no -D) leaves it out. */
#ifdef PDLANG_PRINT_HOOK
__attribute__((weak)) void pdlang_host_print(void *ctx, const char *label, uint32_t ts,
                                             const void *atoms, int32_t n) {
  (void)ctx; (void)atoms;
  fprintf(stderr, "pdlang_host_print: label=%s ts=%u n=%d\n", label ? label : "(null)",
          (unsigned)ts, (int)n);
}
/* The text hook of a module with a `print~` (docs/STATE-ABI.md), under the same guard. */
__attribute__((weak)) void pdlang_host_print_str(void *ctx, uint32_t ts, const char *s) {
  (void)ctx; (void)s;
  fprintf(stderr, "pdlang_host_print_str: ts=%u\n", (unsigned)ts);
}
#endif

/* Slice-0 geometry for test-osc.pd. */
/* Defaults = the CI geometry; tests/tools/sweep.py --geom overrides them with
 * -DSR=<sr>.0 -DBS=<bs> -DNBLK=<blocks>. */
#ifndef SR
#define SR 48000.0
#endif
#ifndef BS
#define BS 480
#endif
#ifndef NBLK
#define NBLK 100
#endif

int main(void) {
  const size_t nOut = 2; /* stereo dac~ */
  const size_t total = nOut * (size_t)BS * (size_t)NBLK; /* 96000 */
  float *buf = (float *)malloc(total * sizeof(float));
  if (!buf) { return 4; }

  pdlang_render(buf, SR, BS, NBLK);

  /* raw float32 little-endian to stdout; host redirects to a file. */
  size_t n = fwrite(buf, sizeof(float), total, stdout);
  fflush(stdout);
  free(buf);
  if (n != total) return 6;
  return 0;
}
