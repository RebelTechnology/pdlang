/* tests/host.c: the test suite's host for a compiled patch object.
 *
 * Usage: <exe> <out.f32> <out.trace> <sample rate> <frames>
 *
 * Renders <frames> stereo frames in 64-frame blocks and writes them as little-endian float32,
 * interleaved (L R L R ...). A patch with an adc~ exports pdlang_process_in (and pdlang_num_inputs)
 * instead of pdlang_process (docs/STATE-ABI.md "Audio input"): it gets tests/input.h's two channels,
 * any further channel zero. Every [print] line goes to <out.trace> as "<ms>\t<text>", the text
 * formatted as Pd's console does (%g floats). Same input and output format as
 * tests/oracle/libpd_render.c, so a check compares the two files directly.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "input.h"

typedef struct { uint32_t type; float f; const char *s; } pdlang_atom; /* 0 bang, 1 float, 2 symbol */

extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
/* A module exports exactly one of the two process entry points. */
extern void pdlang_process(void *ctx, float *const *out, int32_t n) __attribute__((weak));
extern void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n) __attribute__((weak));
extern int32_t pdlang_num_inputs(void) __attribute__((weak));

#define BLOCK 64
#define MAX_IN 64 /* adc~'s highest channel (docs/STATE-ABI.md) */

static FILE *g_trace;
static double g_sr;

void pdlang_host_print(void *ctx, const char *label, uint32_t ts, const pdlang_atom *a, int32_t n) {
  (void)ctx;
  fprintf(g_trace, "%.3f\t%s:", 1000.0 * ts / g_sr, label);
  for (int32_t i = 0; i < n; i++) {
    if (a[i].type == 0) fputs(" bang", g_trace);
    else if (a[i].type == 1) fprintf(g_trace, " %g", (double)a[i].f);
    else fprintf(g_trace, " %s", a[i].s ? a[i].s : "");
  }
  fputc('\n', g_trace);
}

void pdlang_host_print_str(void *ctx, uint32_t ts, const char *s) {
  (void)ctx;
  while (*s) {
    const char *e = strchr(s, '\n');
    int len = e ? (int)(e - s) : (int)strlen(s);
    fprintf(g_trace, "%.3f\t%.*s\n", 1000.0 * ts / g_sr, len, s);
    if (!e) break;
    s = e + 1;
  }
}

void pdlang_host_send(void *ctx, uint32_t hash, uint32_t ts, const float *atoms, int32_t n) {
  (void)ctx; (void)hash; (void)ts; (void)atoms; (void)n;
}

int main(int argc, char **argv) {
  if (argc != 5) {
    fprintf(stderr, "usage: %s <out.f32> <out.trace> <sample rate> <frames>\n", argv[0]);
    return 2;
  }
  g_sr = atof(argv[3]);
  long frames = atol(argv[4]);
  FILE *out = fopen(argv[1], "wb");
  g_trace = fopen(argv[2], "w");
  if (!out || !g_trace) { fprintf(stderr, "cannot open output\n"); return 2; }
  void *ctx = aligned_alloc(16, ((size_t)pdlang_ctx_size() + 15) / 16 * 16);
  if (!ctx) { fprintf(stderr, "out of memory\n"); return 2; }
  pdlang_init(ctx, g_sr);
  float l[BLOCK], r[BLOCK], inter[2 * BLOCK];
  float *const ch[2] = {l, r};
  static float inbuf[MAX_IN][BLOCK]; /* channels past 2 stay zero */
  const float *in[MAX_IN];
  int nin = pdlang_process_in ? (int)pdlang_num_inputs() : 0;
  if (nin < 0 || nin > MAX_IN) { fprintf(stderr, "pdlang_num_inputs() = %d\n", nin); return 2; }
  if (!pdlang_process && !pdlang_process_in) { fprintf(stderr, "no process entry point\n"); return 2; }
  for (int c = 0; c < MAX_IN; c++) in[c] = inbuf[c];
  for (long done = 0; done < frames; done += BLOCK) {
    int n = frames - done < BLOCK ? (int)(frames - done) : BLOCK;
    if (pdlang_process_in) {
      for (int c = 0; c < 2 && c < nin; c++)
        for (int i = 0; i < n; i++) inbuf[c][i] = test_input(done + i, c);
      pdlang_process_in(ctx, in, ch, n);
    } else {
      pdlang_process(ctx, ch, n);
    }
    for (int i = 0; i < n; i++) { inter[2 * i] = l[i]; inter[2 * i + 1] = r[i]; }
    fwrite(inter, sizeof(float), 2 * (size_t)n, out);
  }
  fclose(out);
  fclose(g_trace);
  free(ctx);
  return 0;
}
