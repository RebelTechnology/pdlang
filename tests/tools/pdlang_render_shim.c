/*
 * pdlang Slice-0 render shim (NON-DSP glue only; the DSP hot loop is pdlang's
 * emitted LLVM IR in `pdlang_render`, defined in the linked object).
 *
 * This shim does only argv parsing, buffer allocation, and the f32 file write —
 * no signal processing. It writes the SAME on-disk geometry as
 * tests/tools/render_driver.c: for each block, [blockSize L samples][blockSize R
 * samples], repeated numBlocks times; total = 2*blockSize*numBlocks float32.
 *
 * Usage: <exe> <out.f32> <sampleRate> <blockSize> <numBlocks>
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

/* Defined by pdlang's emitted object (real LLVM IR). */
extern void pdlang_render(float *out, double sr, int blockSize, int numBlocks);

/* The print hook a module with a `print` op imports
 * (docs/STATE-ABI.md "Control output"; ctx = NULL on this ABI). The signal
 * shims only render audio, so this writes ONE diagnostic line per call to
 * STDERR -- never stdout, never the audio buffer. The sweep ignores stderr; the
 * print TRACE is gated by tests/tools/pdlang_print_shim.c (control_vectors.py --pdlang). Weak, so
 * a host object with its own hook wins. */
__attribute__((weak)) void pdlang_host_print(void *ctx, const char *label, uint32_t ts,
                                             const void *atoms, int32_t n) {
  (void)ctx; (void)atoms;
  fprintf(stderr, "pdlang_host_print: label=%s ts=%u n=%d\n", label ? label : "(null)",
          (unsigned)ts, (int)n);
}

/* The text hook of a module with a `print~` (docs/STATE-ABI.md): one diagnostic line per call to STDERR, like the print
 * hook. Weak, so a host object with its own hook wins. */
__attribute__((weak)) void pdlang_host_print_str(void *ctx, uint32_t ts, const char *s) {
  (void)ctx; (void)s;
  fprintf(stderr, "pdlang_host_print_str: ts=%u\n", (unsigned)ts);
}

/* The host-send hook a module with an `s NAME @owl` / `@hv_param` op imports
 * (docs/STATE-ABI.md "Control output"). Like the print hook: ONE diagnostic line per call to STDERR, never the
 * audio buffer; host-send traces are compared by tests/tools/plibpd.py through tests/tools/pdlang_param_shim.c. Weak, so a
 * host object with its own hook wins. Without it such patches (sineosctest, Befaco_Lich_Tuplet_drumsynth_2g1)
 * failed to link in pdref. */
__attribute__((weak)) void pdlang_host_send(void *ctx, int32_t send, uint32_t ts, const void *a,
                                            int32_t n) {
  (void)ctx; (void)a;
  fprintf(stderr, "pdlang_host_send: send=%d ts=%u n=%d\n", (int)send, (unsigned)ts, (int)n);
}

int main(int argc, char **argv) {
  if (argc < 5) {
    fprintf(stderr, "usage: %s <out.f32> <sampleRate> <blockSize> <numBlocks>\n", argv[0]);
    return 2;
  }
  const char *outPath = argv[1];
  const double sr = atof(argv[2]);
  const int bs = atoi(argv[3]);
  const int nblk = atoi(argv[4]);
  if (bs <= 0 || nblk <= 0) { fprintf(stderr, "bad geometry\n"); return 3; }

  const size_t nOut = 2; /* stereo dac~ */
  const size_t total = nOut * (size_t)bs * (size_t)nblk;
  float *buf = (float *)malloc(total * sizeof(float));
  if (!buf) { fprintf(stderr, "oom\n"); return 4; }

  pdlang_render(buf, sr, bs, nblk);

  FILE *f = fopen(outPath, "wb");
  if (!f) { fprintf(stderr, "cannot open %s\n", outPath); free(buf); return 5; }
  if (fwrite(buf, sizeof(float), total, f) != total) {
    fprintf(stderr, "short write\n"); fclose(f); free(buf); return 6;
  }
  fclose(f);
  free(buf);
  printf("OK channels=2 blockSize=%d numBlocks=%d samples=%zu bytes=%zu\n",
         bs, nblk, total, total * sizeof(float));
  return 0;
}
