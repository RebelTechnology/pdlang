/* tests/host.c: the test suite's host for a compiled patch object.
 *
 * Usage: <exe> [--sends] [--block N] <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *        <exe> --info <out.info>   (the module's host-parameter descriptor, write_info below)
 *
 * Renders <frames> stereo frames in 64-frame blocks (N-frame blocks with --block N, the host block of a derived
 * `<row>-hb<N>` row, tools/cases.py; any N from 1 to 8192) and writes them as little-endian float32,
 * interleaved (L R L R ...). A patch with an adc~ exports pdlang_process_in (and pdlang_num_inputs)
 * instead of pdlang_process (docs/STATE-ABI.md "Audio input"): it gets tests/input.h's two channels,
 * any further channel zero. Every [print] line goes to <out.trace> as "<ms>\t<text>", the text
 * formatted as Pd's console does (%g floats). Same input and output format as
 * tests/oracle/libpd_render.c, so a check compares the two files directly.
 *
 * Host events (tests/events.h): each is sent with pdlang_send_message(ctx, hash, delay, ...) before the
 * 64-frame block that starts at its frame, the hash found by the receive's name through
 * pdlang_param_info (docs/STATE-ABI.md "Host message input"), the delay the event's (0 without one); with --block N,
 * before the first block that starts at or after its frame. A name the module
 * does not expose, or a send it refuses, fails the render (exit 3). A list to an hvcc receiver hash is
 * sent to that hash unchecked, as hvcc's hv_sendMessageToReceiver takes it: the module queues a message
 * to a hash no receive of the patch binds and drops it, as hvcc does (docs/STATE-ABI.md "Host message
 * input"), and a module with no host receiver at all, which has no pdlang_send_message, drops it here.
 * A send it refuses (a message shape it does not take) still fails the render.
 * A msg event of floats only is sent as a list of those floats, and one of one bang as a bang; any other msg (a
 * symbol atom, a bang among other atoms) needs host ABI 2's atom call, which this host does not make yet: it fails
 * the render before the first block (exit 3, "needs host ABI 2").
 *
 * --sends (the patch's patches/<family>/<patch>.host-sends marker, tools/render.sh): every host send
 * (pdlang_host_send: a MIDI output object, an `s NAME @hv_param`) is also a trace line,
 * "<ms>\tsend 0x<hash>: <floats>" (%08x, %g; a send of no float, a bang, `bang`), as tests/oracle/hvcc_render.c
 * prints hvcc's send hook.
 * Without it a send prints nothing.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "events.h"
#include "input.h"

typedef struct { uint32_t type; float f; const char *s; } pdlang_atom; /* 0 bang, 1 float, 2 symbol */
typedef struct { /* include/pdlang.h's pdlang_param_info_t */
  const char *name;
  uint32_t hash;
  int32_t type;
  float min, max, def;
  const char *raw;
  const char *vtype;
} pdlang_param_info_t;

extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
/* A module exports exactly one of the two process entry points. */
extern void pdlang_process(void *ctx, float *const *out, int32_t n) __attribute__((weak));
extern void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n) __attribute__((weak));
extern int32_t pdlang_num_inputs(void) __attribute__((weak));
/* Only a module with a host receiver exports these. */
extern int32_t pdlang_send_message(void *ctx, uint32_t receiver_hash, double delay_ms, const float *atoms,
                                   int32_t n) __attribute__((weak));
extern int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info) __attribute__((weak));

/* The hash pdlang_send_message takes for receive `name`; exits 3 when the module does not expose it. */
static uint32_t receiver_hash(const char *name) {
  int32_t n = pdlang_param_info ? pdlang_param_info(0, NULL) : 0;
  for (int32_t i = 0; i < n; i++) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    if ((info.type == 0 || info.type == 2 || info.type == 4) && strcmp(info.name, name) == 0) return info.hash;
  }
  fprintf(stderr, "host: the patch exposes no receive named '%s' to the host (pdlang_param_info)\n", name);
  exit(3);
}

#define BLOCK 64
#define MAX_BLOCK 8192 /* the largest --block */
#define MAX_IN 64 /* adc~'s highest channel (docs/STATE-ABI.md) */

static FILE *g_trace;
static double g_sr;

void pdlang_host_print_str(void *ctx, uint32_t ts, const char *s);

void pdlang_host_print(void *ctx, const char *label, uint32_t ts, const pdlang_atom *a, int32_t n) {
  /* A C external's post (docs/STATE-ABI.md: a print labelled pdlang_post, the line its one symbol atom) is the
   * console line Pd's trace holds, so it is written as one, without the label. */
  if (strcmp(label, "pdlang_post") == 0 && n == 1 && a[0].type == 2 && a[0].s) {
    pdlang_host_print_str(ctx, ts, a[0].s);
    return;
  }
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

static int g_sends;

void pdlang_host_send(void *ctx, uint32_t hash, uint32_t ts, const float *atoms, int32_t n) {
  (void)ctx;
  if (!g_sends) return;
  fprintf(g_trace, "%.3f\tsend 0x%08x:", 1000.0 * ts / g_sr, (unsigned)hash);
  if (n == 0) fputs(" bang", g_trace); /* a bang to an `s NAME @hv_event`: hvcc's hook sees a one-bang message */
  for (int32_t i = 0; i < n; i++) fprintf(g_trace, " %g", (double)atoms[i]);
  fputc('\n', g_trace);
}

static uint32_t f32_bits(float f) {
  uint32_t u;
  memcpy(&u, &f, sizeof u);
  return u;
}

/* --info <file> (the patch's .param-info marker, tools/render.sh): the module's host-parameter descriptor,
 * every pdlang_param_info entry in the line format harness/pdlang_param_shim.c's `info` prints (floats as IEEE-754
 * bits), after a `# inputs <n>` line for a module with input channels; `# no host parameters` for none. */
static int write_info(const char *path) {
  FILE *f = fopen(path, "w");
  if (!f) { fprintf(stderr, "cannot open %s\n", path); return 2; }
  int nin = pdlang_process_in ? (int)pdlang_num_inputs() : 0;
  if (nin > 0) fprintf(f, "# inputs %d\n", nin);
  int32_t k = pdlang_param_info ? pdlang_param_info(0, NULL) : 0;
  for (int32_t i = 0; i < k; i++) {
    pdlang_param_info_t p;
    if (pdlang_param_info(i, &p) != k) { fprintf(stderr, "host: pdlang_param_info(%d) != %d\n", (int)i, (int)k); return 5; }
    fprintf(f, "param %d %s hash=0x%08X type=%d min=0x%08X max=0x%08X def=0x%08X raw=%s vtype=%s\n", (int)i, p.name,
            (unsigned)p.hash, (int)p.type, (unsigned)f32_bits(p.min), (unsigned)f32_bits(p.max),
            (unsigned)f32_bits(p.def), p.raw, p.vtype);
  }
  if (k == 0) fputs("# no host parameters\n", f);
  fclose(f);
  return 0;
}

int main(int argc, char **argv) {
  if (argc == 3 && strcmp(argv[1], "--info") == 0) return write_info(argv[2]);
  int block = BLOCK;
  for (;;) {
    if (argc > 1 && strcmp(argv[1], "--sends") == 0) {
      g_sends = 1;
      argv[1] = argv[0];
      argv++;
      argc--;
    } else if (argc > 2 && strcmp(argv[1], "--block") == 0) {
      block = atoi(argv[2]);
      if (block < 1 || block > MAX_BLOCK) { fprintf(stderr, "host: --block %s: not 1 to %d\n", argv[2], MAX_BLOCK); return 2; }
      argv[2] = argv[0];
      argv += 2;
      argc -= 2;
    } else {
      break;
    }
  }
  if (argc != 5 && argc != 6) {
    fprintf(stderr, "usage: %s [--sends] [--block N] <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]\n",
            argv[0]);
    return 2;
  }
  g_sr = atof(argv[3]);
  long frames = atol(argv[4]);
  int nev, next = 0;
  test_event *ev = test_events_read(argc == 6 ? argv[5] : NULL, &nev);
  uint32_t *hash = malloc(((size_t)nev + 1) * sizeof *hash);
  if (!hash) { fprintf(stderr, "out of memory\n"); return 2; }
  for (int i = 0; i < nev; i++) {
    /* A msg event of floats only, or of one bang, is ABI 1's list / float / bang send; a symbol, or a bang among
     * other atoms, needs host ABI 2's atom call (docs/DESIGN-host-abi.md), which this host does not make. */
    const test_event *e = &ev[i];
    if (e->kind == 3 && !test_event_floats_only(e) && !(e->n == 1 && e->type[0] == TEST_ATOM_BANG)) {
      fprintf(stderr, "host: event %d (frame %ld, '%s'): a message with a symbol, or a bang among other atoms, needs "
              "host ABI 2 (pdlang_send), which this host does not call\n", i + 1, e->frame, e->name);
      return 3;
    }
    hash[i] = e->by_hash ? e->hash : receiver_hash(e->name);
  }
  FILE *out = fopen(argv[1], "wb");
  g_trace = fopen(argv[2], "w");
  if (!out || !g_trace) { fprintf(stderr, "cannot open output\n"); return 2; }
  void *ctx = aligned_alloc(16, ((size_t)pdlang_ctx_size() + 15) / 16 * 16);
  if (!ctx) { fprintf(stderr, "out of memory\n"); return 2; }
  pdlang_init(ctx, g_sr);
  /* One allocation: L, R, the interleaved block, then MAX_IN input channels (those past 2 stay zero). */
  float *mem = calloc((size_t)(4 + MAX_IN) * (size_t)block, sizeof(float));
  if (!mem) { fprintf(stderr, "out of memory\n"); return 2; }
  float *l = mem, *r = mem + block, *inter = mem + 2 * block;
  float *const ch[2] = {l, r};
  float *inbuf[MAX_IN];
  for (int c = 0; c < MAX_IN; c++) inbuf[c] = mem + (size_t)(4 + c) * (size_t)block;
  const float *in[MAX_IN];
  int nin = pdlang_process_in ? (int)pdlang_num_inputs() : 0;
  if (nin < 0 || nin > MAX_IN) { fprintf(stderr, "pdlang_num_inputs() = %d\n", nin); return 2; }
  if (!pdlang_process && !pdlang_process_in) { fprintf(stderr, "no process entry point\n"); return 2; }
  for (int c = 0; c < MAX_IN; c++) in[c] = inbuf[c];
  for (long done = 0; done < frames; done += block) {
    int n = frames - done < block ? (int)(frames - done) : block;
    for (; next < nev && ev[next].frame <= done; next++) {
      test_event *e = &ev[next];
      int bang = e->kind == 3 && e->n == 1 && e->type[0] == TEST_ATOM_BANG; /* a msg of one bang: no value */
      if (e->by_hash && !pdlang_send_message) continue;
      if (!pdlang_send_message(ctx, hash[next], e->delay_ms, e->value, bang ? 0 : e->n)) {
        fprintf(stderr, "host: pdlang_send_message refused event %d (frame %ld, '%s')\n", next + 1, ev[next].frame,
                ev[next].name);
        return 3;
      }
    }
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
  free(mem);
  free(ev);
  free(hash);
  return 0;
}
