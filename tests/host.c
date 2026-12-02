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
 * Host events (tests/events.h): each named one is sent with pdlang_send(ctx, index, delay, atoms, n) before the
 * 64-frame block that starts at its frame, the index the receive's input entry in pdlang_param_info
 * (docs/STATE-ABI.md "Host message input"), the delay the event's (0 without one); with --block N,
 * before the first block that starts at or after its frame. A bang is n = 0 atoms, a float one float atom, a list its
 * float atoms, a msg its typed atoms (one of one bang as a bang, n = 0). A name the module
 * does not expose, or a send it refuses, fails the render (exit 3). A list or msg to an hvcc receiver hash
 * goes to the index of the input entry with that hash (the descriptor's hash field, read once before the first
 * block). A hash no entry has (a receiver the patch does not bind) is skipped, as hvcc's hv_sendMessageToReceiver
 * queues and drops a message to it, and the count of such events goes to stderr after the render. A send the module
 * refuses (a message shape it does not take) still fails the render.
 * An event expected refused (`!#<index>` or `!<name>`, tests/events.h) is sent with pdlang_send to that index, or to
 * the index of the descriptor entry of that name whatever its type, and fails the render (exit 3) unless the module
 * answers 0.
 *
 * --sends (the patch's patches/<family>/<patch>.host-sends marker, tools/render.sh): every host send
 * (pdlang_host_send: a MIDI output object, an `s NAME @hv_param`) is also a trace line,
 * "<ms>\tsend 0x<hash>: <floats>" (%08x, %g; a send of no float, a bang, `bang`), as tests/oracle/hvcc_render.c
 * prints hvcc's send hook; <hash> is that of the pdlang_param_info entry the call's index names.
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
extern int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n)
    __attribute__((weak));
extern int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info) __attribute__((weak));

/* The pdlang_param_info index of the entry named `name`: an input entry (type 0, 2 or 4) when `input`, else of any
 * type; exits 3 when the module has none. */
static int32_t entry_index(const char *name, int input) {
  int32_t n = pdlang_param_info ? pdlang_param_info(0, NULL) : 0;
  for (int32_t i = 0; i < n; i++) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    if ((!input || info.type == 0 || info.type == 2 || info.type == 4) && strcmp(info.name, name) == 0) return i;
  }
  fprintf(stderr, "host: the patch exposes no %s named '%s' to the host (pdlang_param_info)\n",
          input ? "receive" : "entry", name);
  exit(3);
}

/* The pdlang_param_info index of the input entry (type 0, 2 or 4) whose hash is `hash`, or -1 for none. */
static int32_t hash_index(uint32_t hash) {
  int32_t n = pdlang_param_info ? pdlang_param_info(0, NULL) : 0;
  for (int32_t i = 0; i < n; i++) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    if ((info.type == 0 || info.type == 2 || info.type == 4) && info.hash == hash) return i;
  }
  return -1;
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

/* `send` indexes the send's pdlang_param_info entry (type 1, 3 or 5); the line names the entry's hash, as hvcc's
 * oracle prints its hook's (tests/oracle/hvcc_render.c), so the two traces compare. */
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts, const pdlang_atom *atoms, int32_t n) {
  (void)ctx;
  if (!g_sends) return;
  pdlang_param_info_t info;
  int32_t k = pdlang_param_info ? pdlang_param_info(0, NULL) : 0;
  if (send < 0 || send >= k) {
    fprintf(stderr, "host: pdlang_host_send: send index %d past the descriptor's %d entries\n", (int)send, (int)k);
    exit(3);
  }
  pdlang_param_info(send, &info);
  fprintf(g_trace, "%.3f\tsend 0x%08x:", 1000.0 * ts / g_sr, (unsigned)info.hash);
  if (n == 0) fputs(" bang", g_trace); /* a bang to an `s NAME @hv_event`: hvcc's hook sees a one-bang message */
  for (int32_t i = 0; i < n; i++) fprintf(g_trace, " %g", (double)atoms[i].f);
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
  /* Per event: the receive's pdlang_param_info index (an event by name, hash or `!` target; -1 for a hash no entry
   * has). */
  int32_t *index = malloc(((size_t)nev + 1) * sizeof *index);
  if (!index) { fprintf(stderr, "out of memory\n"); return 2; }
  int skipped = 0;
  for (int i = 0; i < nev; i++) {
    const test_event *e = &ev[i];
    if (e->refused && !pdlang_send) {
      fprintf(stderr, "host: event %d (frame %ld, '!%s') is expected refused, but the module has no pdlang_send\n",
              i + 1, e->frame, e->name);
      return 3;
    }
    index[i] = e->by_hash ? hash_index(e->hash) : e->by_index ? (int32_t)e->index : entry_index(e->name, !e->refused);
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
      int n = bang ? 0 : e->n, rc;
      if (e->by_hash && index[next] < 0) {
        skipped++;
        continue;
      }
      pdlang_atom a[TEST_EVENT_MAX];
      for (int k = 0; k < n; k++) {
        a[k].type = e->kind == 3 ? (uint32_t)e->type[k] : 1u;
        a[k].f = e->kind == 3 && e->type[k] != TEST_ATOM_FLOAT ? 0.0f : e->value[k];
        a[k].s = e->kind == 3 && e->type[k] == TEST_ATOM_SYMBOL ? e->sym[k] : NULL;
      }
      rc = pdlang_send ? pdlang_send(ctx, index[next], e->delay_ms, a, n) : 0;
      if (e->refused ? rc != 0 : !rc) {
        fprintf(stderr, "host: pdlang_send %s event %d (frame %ld, '%s%s')\n",
                e->refused ? "accepted the expected-refused" : "refused", next + 1, e->frame, e->refused ? "!" : "",
                e->name);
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
  if (skipped)
    fprintf(stderr, "host: %d event(s) to an hvcc receiver hash with no pdlang_param_info entry skipped\n", skipped);
  free(ctx);
  free(mem);
  free(ev);
  free(index);
  return 0;
}
