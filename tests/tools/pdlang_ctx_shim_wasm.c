/*
 * pdlang persistent-state ABI WASM render shim.
 * NON-DSP glue only: the DSP is pdlang's emitted LLVM IR in `pdlang_init` /
 * `pdlang_process` (linked wasm object, `pdlang render-emit-ctx-wasm`).
 *
 * The wasm analogue of tests/tools/pdlang_ctx_shim.c's DEFAULT path, with the
 * geometry compiled in exactly like tests/tools/pdlang_render_shim_wasm.c
 * (sr=48000, bs=480, nblk=100 => 96000 samples/channel) so it runs through the
 * unchanged tests/tools/wasm_candidate.sh via PDLANG_WASM. Writes raw float32 to
 * stdout; the host redirects it to a file. See docs/STATE-ABI.md.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Defined by pdlang's emitted wasm object (real LLVM IR). */
extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
extern void pdlang_process(void *ctx, float *const *out, int32_t n);

/* The print hook a module with a `print` op imports
 * (docs/STATE-ABI.md "Control output"). Writes ONE diagnostic line per call to
 * STDERR -- NEVER stdout: this shim's stdout IS the audio stream. Compiled ONLY
 * with -DPDLANG_PRINT_HOOK (tests/tools/sweep.py passes it), like
 * pdlang_render_shim_wasm.c: fprintf pulls wasi-libc's vfprintf into the module. */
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

/* Same geometry as pdlang_render_shim_wasm.c (keep in sync with wasm_candidate.sh). */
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
  const size_t total = 2 * (size_t)BS * (size_t)NBLK; /* 96000 */
  float *buf = (float *)malloc(total * sizeof(float));
  const size_t sz = (size_t)pdlang_ctx_size(); /* whole 16-byte units */
  void *ctx = aligned_alloc(16, sz);
  if (!buf || !ctx) { return 4; }
  memset(ctx, 0xA5, sz); /* garbage: pdlang_init must initialise every cell */

  pdlang_init(ctx, SR);
  for (int b = 0; b < NBLK; ++b) {
    float *blk = buf + (size_t)2 * BS * b; /* [BS L][BS R] */
    float *const ch[2] = {blk, blk + BS};
    pdlang_process(ctx, ch, BS);
  }

  size_t n = fwrite(buf, sizeof(float), total, stdout);
  fflush(stdout);
  free(ctx);
  free(buf);
  if (n != total) return 6;
  return 0;
}
