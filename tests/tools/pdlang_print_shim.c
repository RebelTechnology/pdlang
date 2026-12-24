/*
 * pdlang print-trace shim — the pdlang side of the
 * tests/pd/control vector oracle (`tests/tools/control_vectors.py --pdlang BIN`).
 * NON-DSP glue only: the control schedule is pdlang's emitted LLVM IR in
 * `pdlang_init` / `pdlang_process` (ctx ABI, `pdlang render-emit-ctx[-wasm|-arm]`),
 * which calls the imported hook below for every `print` (docs/STATE-ABI.md).
 *
 * One source for all three targets: native (gcc), wasm32-wasip1 (wasi-sdk,
 * run under wasmtime) and thumbv7em (arm-none-eabi-gcc hard-float link only).
 *
 * The text is hvcc's, op for op:
 *   - tests/src/test_control.c:25-27 printHook:
 *       printf("[@ %.3f] %s: %s\n", hv_samplesToMilliseconds(c, ts), name, s);
 *   - static/HeavyContext.hpp:38 samplesToMilliseconds(n) =
 *       (float) (1000.0*n/sampleRate)   (double math, rounded to float)
 *   - static/HvMessage.c:161-201 msg_toString: one token per element joined by
 *     ONE space: bang -> "bang", float -> "%g" (the f32 promoted to double),
 *     symbol -> "%s".
 *   - tests/src/test_control.c main: hv_heavy_new(48000.0), BLOCK_SIZE 1024,
 *     argv[1] iterations of process (default 1).
 *
 * Usage: <exe> [numIterations [sampleRate]]   (trace on stdout, nothing else on stdout)
 * The optional sampleRate (default 48000, hvcc's template main) is passed to
 * pdlang_init and used for the printed ms -- a sample-rate row of control_vectors.py.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
  uint32_t type; /* 0 bang, 1 float, 2 symbol */
  float f;
  const char *s;
} pdlang_atom;

/* Defined by pdlang's emitted object (real LLVM IR). */
extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
extern void pdlang_process(void *ctx, float *const *out, int32_t n);

#define SAMPLE_RATE 48000.0
#define BLOCK_SIZE 1024

static double g_sr = SAMPLE_RATE;

/* The hook pdlang's module imports. ctx is the pointer passed to pdlang_init /
 * pdlang_process (unused here: one context, sr kept in g_sr). */
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples,
                       const pdlang_atom *atoms, int32_t n) {
  (void)ctx;
  char buf[4096];
  size_t pos = 0;
  buf[0] = '\0';
  for (int32_t i = 0; i < n; ++i) {
    char tok[256];
    switch (atoms[i].type) {
      case 0: snprintf(tok, sizeof tok, "%s", "bang"); break;
      case 1: snprintf(tok, sizeof tok, "%g", (double)atoms[i].f); break;
      case 2: snprintf(tok, sizeof tok, "%s", atoms[i].s ? atoms[i].s : "(null)"); break;
      default: snprintf(tok, sizeof tok, "?%u", (unsigned)atoms[i].type); break;
    }
    size_t l = strlen(tok);
    if (pos + l + 2 >= sizeof buf) break;
    if (i > 0) buf[pos++] = ' ';
    memcpy(buf + pos, tok, l + 1);
    pos += l;
  }
  const float ms = (float)(1000.0 * (double)ts_samples / g_sr);
  printf("[@ %.3f] %s: %s\n", ms, label, buf);
}

/* The text hook of a module with a `print~` (docs/STATE-ABI.md): `s` holds the block's nine lines, each ended by a
 * newline; each is printed as `[@ <ms>] <line>`, as a control print's line. */
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s) {
  (void)ctx;
  const float ms = (float)(1000.0 * (double)ts_samples / g_sr);
  while (*s) {
    const char *e = strchr(s, '\n');
    const size_t len = e ? (size_t)(e - s) : strlen(s);
    printf("[@ %.3f] %.*s\n", ms, (int)len, s);
    if (!e) break;
    s = e + 1;
  }
}

int main(int argc, char **argv) {
  const int iters = (argc > 1) ? atoi(argv[1]) : 1;
  if (argc > 2) g_sr = atof(argv[2]);
  const size_t sz = (size_t)pdlang_ctx_size(); /* whole 16-byte units */
  void *ctx = aligned_alloc(16, sz ? sz : 16);
  float *out = (float *)malloc(2 * BLOCK_SIZE * sizeof(float));
  if (!ctx || !out) return 4;
  memset(ctx, 0xA5, sz); /* garbage: pdlang_init must initialise every cell */
  pdlang_init(ctx, g_sr);
  float *const ch[2] = {out, out + BLOCK_SIZE};
  for (int i = 0; i < iters; ++i) pdlang_process(ctx, ch, BLOCK_SIZE);
  fflush(stdout);
  free(out);
  free(ctx);
  return 0;
}
