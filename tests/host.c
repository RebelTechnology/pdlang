/* tests/host.c: the test suite's host for a compiled patch object.
 *
 * Usage: <exe> [--sends] [--block N] [--heap B] <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *        <exe> --info <out.info>   (the module's host-parameter descriptor, write_info below)
 *
 * The ctx is one allocation of pdlang_ctx_size() bytes given to pdlang_init, which places the C externals heap of
 * pdlang_heap_size() bytes after the blocks. With --heap B (a patch's HOST_HEAP argument, tools/render.sh; B a multiple
 * of 16 from 0 to 1 GiB) the host places the ctx itself (docs/STATE-ABI.md "Blocks"): one 16-aligned allocation per
 * block of pdlang_block_info, and a heap of B bytes apart (NULL for 0), given to pdlang_init_blocks.
 *
 * Renders <frames> stereo frames in 64-frame blocks (N-frame blocks with --block N, the host block of a derived
 * `<row>-hb<N>` row, tools/cases.py; any N from 1 to 8192) and writes them as little-endian float32,
 * interleaved (L R L R ...). A patch with an adc~ (pdlang_num_inputs() > 0) is run through pdlang_process_in
 * (docs/STATE-ABI.md "Audio input"): it gets tests/input.h's two channels, any further channel zero; every other
 * patch through pdlang_process. Every [print] line goes to <out.trace> as "<ms>\t<text>", the text
 * formatted as Pd's console does (%g floats). Same input and output format as
 * tests/oracle/libpd_render.c, so a check compares the two files directly.
 *
 * Host events (tests/events.h): each named one is sent with pdlang_send(ctx, index, delay, atoms, n) before the
 * 64-frame block that starts at its frame, the index the receive's input entry in pdlang_param_info
 * (docs/STATE-ABI.md "Host message input"), the delay the event's (0 without one); with --block N,
 * before the first block that starts at or after its frame. A bang is n = 0 atoms, a float one float atom, a list its
 * float atoms, a msg its typed atoms (one of one bang as a bang, n = 0). A name the module
 * does not expose, or a send it refuses, fails the render (exit 3). A list or msg to an hvcc receiver hash
 * goes to the index of the input entry whose name has that hash (hvcc's hash of each entry's name, computed once
 * before the first block). A hash no entry has (a receiver the patch does not bind) is skipped, as hvcc's hv_sendMessageToReceiver
 * queues and drops a message to it, and the count of such events goes to stderr after the render. A send the module
 * refuses (a message shape it does not take) still fails the render.
 * An event expected refused (`!#<index>` or `!<name>`, tests/events.h) is sent with pdlang_send to that index, or to
 * the index of the descriptor entry of that name whatever its type, and fails the render (exit 3) unless the module
 * answers 0.
 *
 * --sends (the -sends qualifier of the patch's hvcc golden, tools/render.sh): every host send
 * (pdlang_host_send: a MIDI output object, an `s NAME @hv_param`) is also a trace line,
 * "<ms>\tsend 0x<hash>: <floats>" (%08x, %g; a send of no float, a bang, `bang`), as tests/oracle/hvcc_render.c
 * prints hvcc's send hook; <hash> is hvcc's hash of the name of the pdlang_param_info entry the call's index names.
 * Without it a send prints nothing.
 *
 * Built with -DHOST_GUI (host-gui.o: a HOST_GUI patch's rows, rules.mk; its module compiled with -fhost-gui), the
 * host also takes `--gui <patch.gui>` (tests/gui_events.h) before the other arguments: after pdlang_init it maps each
 * event's id to its index in the module's box table (pdlang_box_info; an id the table lacks fails the render, exit
 * 3), and performs each event before the 64-frame block that starts at its frame, after the block's host events: a
 * `gui` event through pdlang_gui_input(ctx, index, delay, atoms, n), a `click` through pdlang_box_click(ctx, index,
 * delay), failing the render (exit 3) on a refusal, or, for a `!` event, on an acceptance. It defines
 * pdlang_host_gui, which writes each displayed value as a trace line "<ms>\tgui <id>: <atoms>" (floats %g, a symbol
 * as written, `bang` for a bng), the form tests/oracle/libpd_gui.c prints. A build without HOST_GUI names none of
 * these entry points.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "events.h"
#include "input.h"
#ifdef HOST_GUI
#include "gui_events.h"
#endif

typedef struct { uint32_t type; float f; const char *s; } pdlang_atom; /* 0 bang, 1 float, 2 symbol */
typedef struct { /* include/pdlang.h's pdlang_param_info_t */
  const char *name;
  int32_t type;
  float min, max, def;
  const char *raw;
  const char *vtype;
} pdlang_param_info_t;

typedef struct { /* include/pdlang.h's pdlang_block_info_t */
  const char *name;
  uint32_t size, align;
  int32_t access;
  uint32_t per_sample, offset;
} pdlang_block_info_t;

/* Every module defines every entry point (docs/STATE-ABI.md "Entry points"); one its patch does not use is a stub. */
extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
extern void pdlang_init_blocks(void *const *blocks, double sr, void *heap, uint32_t heap_bytes);
extern int32_t pdlang_block_info(int32_t index, pdlang_block_info_t *info);
extern void pdlang_process(void *ctx, float *const *out, int32_t n);
extern void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);
extern int32_t pdlang_num_inputs(void);
extern int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);
extern int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);

/* The pdlang_param_info index of the entry named `name`: an input entry (type 0, 2 or 4) when `input`, else of any
 * type; exits 3 when the module has none. */
static int32_t entry_index(const char *name, int input) {
  int32_t n = pdlang_param_info(0, NULL);
  for (int32_t i = 0; i < n; i++) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    if ((!input || info.type == 0 || info.type == 2 || info.type == 4) && strcmp(info.name, name) == 0) return i;
  }
  fprintf(stderr, "host: the patch exposes no %s named '%s' to the host (pdlang_param_info)\n",
          input ? "receive" : "entry", name);
  exit(3);
}

/* hvcc's name hash (HvUtils.c hv_string_to_hash; crates/pdlang-control/src/control/prims.rs hv_hash_str), which
 * hvcc's API addresses a receiver by and its oracle labels a send with. The descriptor does not carry it. */
static uint32_t hv_hash(const char *str) {
  const uint32_t m = 0x5bd1e995;
  size_t len = strlen(str);
  uint32_t x = (uint32_t)len;
  const unsigned char *s = (const unsigned char *)str;
  while (len >= 4) {
    uint32_t k = (uint32_t)s[0] | (uint32_t)s[1] << 8 | (uint32_t)s[2] << 16 | (uint32_t)s[3] << 24;
    k *= m;
    k ^= k >> 24;
    k *= m;
    x *= m;
    x ^= k;
    s += 4;
    len -= 4;
  }
  switch (len) {
    case 3: x ^= (uint32_t)s[2] << 16; /* fall through */
    case 2: x ^= (uint32_t)s[1] << 8;  /* fall through */
    case 1: x ^= (uint32_t)s[0]; x *= m;
  }
  x ^= x >> 13;
  x *= m;
  x ^= x >> 15;
  return x;
}

/* hvcc's hash of each descriptor entry's name, by index, computed once (entry_hash). */
static uint32_t *g_hash;

/* hvcc's hash of the name of descriptor entry i (0 <= i < the entry count). */
static uint32_t entry_hash(int32_t i) {
  if (!g_hash) {
    int32_t n = pdlang_param_info(0, NULL);
    g_hash = malloc(((size_t)n + 1) * sizeof *g_hash);
    if (!g_hash) { fprintf(stderr, "out of memory\n"); exit(2); }
    for (int32_t k = 0; k < n; k++) {
      pdlang_param_info_t info;
      pdlang_param_info(k, &info);
      g_hash[k] = hv_hash(info.name);
    }
  }
  return g_hash[i];
}

/* The pdlang_param_info index of the input entry (type 0, 2 or 4) whose name has hvcc's hash `hash`, or -1 for
 * none. */
static int32_t hash_index(uint32_t hash) {
  int32_t n = pdlang_param_info(0, NULL);
  for (int32_t i = 0; i < n; i++) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    if ((info.type == 0 || info.type == 2 || info.type == 4) && entry_hash(i) == hash) return i;
  }
  return -1;
}

#define BLOCK 64
#define MAX_BLOCK 8192 /* the largest --block */
#define MAX_IN 64 /* adc~'s highest channel (docs/STATE-ABI.md) */
#define MAX_HEAP (1L << 30) /* the largest --heap */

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

/* The C externals runtime's posts made outside a message (those of pdlang_init / pdlang_init_blocks: a box left
 * inert, a heap below the boxes' minimum, a constructor's own; a class's setup posts to no ctx's hook) reach only the
 * hook the host gives pdlang_ext_set_print before the init (docs/USER-GUIDE.md). Only an object with C externals
 * defines it, so the reference is weak: null in the link of any other object. Such a post is written as a post inside
 * a message is, at the frame of the block being processed (0 during the init). */
typedef void (*ext_print_fn)(void *ud, int level, const char *line);
extern int pdlang_ext_set_print(void *ctx, ext_print_fn print, void *ud) __attribute__((weak));
static long g_frame;

static void ext_post(void *ctx, int level, const char *line) {
  (void)level;
  pdlang_host_print_str(ctx, (uint32_t)g_frame, line);
}

static int g_sends;

/* `send` indexes the send's pdlang_param_info entry (type 1, 3 or 5); the line names hvcc's hash of the entry's name,
 * as hvcc's oracle prints its hook's (tests/oracle/hvcc_render.c), so the two traces compare. */
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts, const pdlang_atom *atoms, int32_t n) {
  (void)ctx;
  if (!g_sends) return;
  int32_t k = pdlang_param_info(0, NULL);
  if (send < 0 || send >= k) {
    fprintf(stderr, "host: pdlang_host_send: send index %d past the descriptor's %d entries\n", (int)send, (int)k);
    exit(3);
  }
  fprintf(g_trace, "%.3f\tsend 0x%08x:", 1000.0 * ts / g_sr, (unsigned)entry_hash(send));
  if (n == 0) fputs(" bang", g_trace); /* a bang to an `s NAME @hv_event`: hvcc's hook sees a one-bang message */
  for (int32_t i = 0; i < n; i++) fprintf(g_trace, " %g", (double)atoms[i].f);
  fputc('\n', g_trace);
}

#ifdef HOST_GUI
typedef struct { const char *id; const char *cls; uint32_t flags; } pdlang_box_info_t; /* include/pdlang.h's */
extern int32_t pdlang_box_count(void);
extern int32_t pdlang_box_info(int32_t index, pdlang_box_info_t *info);
extern int32_t pdlang_gui_input(void *ctx, int32_t index, double delay_ms, const pdlang_atom *atoms, int32_t n);
extern int32_t pdlang_box_click(void *ctx, int32_t index, double delay_ms);

/* The table index of the box whose id is `id`; exits 3 when the module lists none. */
static int32_t box_index(const char *id) {
  int32_t n = pdlang_box_count();
  for (int32_t i = 0; i < n; i++) {
    pdlang_box_info_t info;
    if (pdlang_box_info(i, &info) && strcmp(info.id, id) == 0) return i;
  }
  fprintf(stderr, "host: the module lists no box %s (pdlang_box_info, %d boxes)\n", id, (int)n);
  exit(3);
}

/* A displayed value (docs/DESIGN-host-gui.md section 4): one line, as tests/oracle/libpd_gui.c prints it. */
void pdlang_host_gui(void *ctx, int32_t index, uint32_t ts, const pdlang_atom *atoms, int32_t n) {
  (void)ctx;
  pdlang_box_info_t info;
  if (!pdlang_box_info(index, &info)) {
    fprintf(stderr, "host: pdlang_host_gui: box index %d past the table's %d boxes\n", (int)index,
            (int)pdlang_box_count());
    exit(3);
  }
  fprintf(g_trace, "%.3f\tgui %s:", 1000.0 * ts / g_sr, info.id);
  if (strcmp(info.cls, "bng") == 0) fputs(" bang", g_trace);
  for (int32_t i = 0; i < n; i++) {
    if (atoms[i].type == 1) fprintf(g_trace, " %g", (double)atoms[i].f);
    else if (atoms[i].type == 2) fprintf(g_trace, " %s", atoms[i].s ? atoms[i].s : "");
  }
  fputc('\n', g_trace);
}

/* Performs gui event e on box `index`; 3 when the module's answer is not the one the event expects, else 0. */
static int gui_act(void *ctx, const gui_event *e, int32_t index, int k) {
  pdlang_atom a[TEST_EVENT_MAX];
  for (int i = 0; i < e->n; i++) {
    a[i].type = (uint32_t)e->type[i];
    a[i].f = e->type[i] == TEST_ATOM_FLOAT ? e->value[i] : 0.0f;
    a[i].s = e->type[i] == TEST_ATOM_SYMBOL ? e->sym[i] : NULL;
  }
  int32_t rc = e->click ? pdlang_box_click(ctx, index, e->delay_ms) : pdlang_gui_input(ctx, index, e->delay_ms, a, e->n);
  if (e->refused ? rc != 0 : !rc) {
    char what[GUI_ID_MAX + 32];
    if (e->by_index) snprintf(what, sizeof what, "#%ld", e->index);
    else snprintf(what, sizeof what, "%s", e->id);
    fprintf(stderr, "host: %s %s gui event %d (frame %ld, '%s%s')\n", e->click ? "pdlang_box_click" : "pdlang_gui_input",
            e->refused ? "accepted the expected-refused" : "refused", k + 1, e->frame, e->refused ? "!" : "", what);
    return 3;
  }
  return 0;
}
#endif

static uint32_t f32_bits(float f) {
  uint32_t u;
  memcpy(&u, &f, sizeof u);
  return u;
}

/* --info <file> (an -info golden's patch, tools/render.sh): the module's host-parameter descriptor,
 * every pdlang_param_info entry in the line format tests/tools/pdlang_param_shim.c's `info` prints (floats as IEEE-754
 * bits), after a `# inputs <n>` line for a module with input channels; `# no host parameters` for none. */
static int write_info(const char *path) {
  FILE *f = fopen(path, "w");
  if (!f) { fprintf(stderr, "cannot open %s\n", path); return 2; }
  int nin = (int)pdlang_num_inputs();
  if (nin > 0) fprintf(f, "# inputs %d\n", nin);
  int32_t k = pdlang_param_info(0, NULL);
  for (int32_t i = 0; i < k; i++) {
    pdlang_param_info_t p;
    if (pdlang_param_info(i, &p) != k) { fprintf(stderr, "host: pdlang_param_info(%d) != %d\n", (int)i, (int)k); return 5; }
    fprintf(f, "param %d %s hash=0x%08X type=%d min=0x%08X max=0x%08X def=0x%08X raw=%s vtype=%s\n", (int)i, p.name,
            (unsigned)entry_hash(i), (int)p.type, (unsigned)f32_bits(p.min), (unsigned)f32_bits(p.max),
            (unsigned)f32_bits(p.def), p.raw, p.vtype);
  }
  if (k == 0) fputs("# no host parameters\n", f);
  fclose(f);
  return 0;
}

int main(int argc, char **argv) {
  if (argc == 3 && strcmp(argv[1], "--info") == 0) return write_info(argv[2]);
  int block = BLOCK;
  long heap = -1; /* --heap B, or -1: the flat init */
#ifdef HOST_GUI
  const char *gui_path = NULL;
#endif
  for (;;) {
#ifdef HOST_GUI
    if (argc > 2 && strcmp(argv[1], "--gui") == 0) {
      gui_path = argv[2];
      argv[2] = argv[0];
      argv += 2;
      argc -= 2;
      continue;
    }
#endif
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
    } else if (argc > 2 && strcmp(argv[1], "--heap") == 0) {
      char *end;
      heap = strtol(argv[2], &end, 10);
      if (*end || heap < 0 || heap > MAX_HEAP || heap % 16) {
        fprintf(stderr, "host: --heap %s: not a multiple of 16 from 0 to %ld\n", argv[2], (long)MAX_HEAP);
        return 2;
      }
      argv[2] = argv[0];
      argv += 2;
      argc -= 2;
    } else {
      break;
    }
  }
  if (argc != 5 && argc != 6) {
    fprintf(stderr,
            "usage: %s [--sends] [--block N] [--heap B] <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]\n",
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
    index[i] = e->by_hash ? hash_index(e->hash) : e->by_index ? (int32_t)e->index : entry_index(e->name, !e->refused);
  }
  FILE *out = fopen(argv[1], "wb");
  g_trace = fopen(argv[2], "w");
  if (!out || !g_trace) { fprintf(stderr, "cannot open output\n"); return 2; }
  void *ctx, **blocks = NULL, *heap_mem = NULL;
  int32_t nblocks = 0;
  if (heap < 0) {
    ctx = aligned_alloc(16, ((size_t)pdlang_ctx_size() + 15) / 16 * 16);
    if (!ctx) { fprintf(stderr, "out of memory\n"); return 2; }
    if (pdlang_ext_set_print) pdlang_ext_set_print(ctx, ext_post, ctx);
    pdlang_init(ctx, g_sr);
  } else {
    nblocks = pdlang_block_info(0, NULL);
    blocks = calloc((size_t)nblocks + 1, sizeof *blocks);
    if (!blocks || nblocks < 1) { fprintf(stderr, "host: pdlang_block_info: %d blocks\n", (int)nblocks); return 2; }
    for (int32_t i = 0; i < nblocks; i++) {
      pdlang_block_info_t bi;
      pdlang_block_info(i, &bi);
      blocks[i] = aligned_alloc(bi.align < 16 ? 16 : bi.align, ((size_t)bi.size + 15) / 16 * 16);
      if (!blocks[i]) { fprintf(stderr, "out of memory\n"); return 2; }
    }
    if (heap > 0 && !(heap_mem = aligned_alloc(16, (size_t)heap))) { fprintf(stderr, "out of memory\n"); return 2; }
    ctx = blocks[0];
    if (pdlang_ext_set_print) pdlang_ext_set_print(ctx, ext_post, ctx);
    pdlang_init_blocks(blocks, g_sr, heap_mem, (uint32_t)heap);
  }
#ifdef HOST_GUI
  /* Per gui event: its box's table index (a `!#<index>` event's own). */
  int ngev, gnext = 0;
  gui_event *gev = gui_events_read(gui_path, &ngev);
  int32_t *gindex = malloc(((size_t)ngev + 1) * sizeof *gindex);
  if (!gindex) { fprintf(stderr, "out of memory\n"); return 2; }
  for (int i = 0; i < ngev; i++) gindex[i] = gev[i].by_index ? (int32_t)gev[i].index : box_index(gev[i].id);
#endif
  /* One allocation: L, R, the interleaved block, then MAX_IN input channels (those past 2 stay zero). */
  float *mem = calloc((size_t)(4 + MAX_IN) * (size_t)block, sizeof(float));
  if (!mem) { fprintf(stderr, "out of memory\n"); return 2; }
  float *l = mem, *r = mem + block, *inter = mem + 2 * block;
  float *const ch[2] = {l, r};
  float *inbuf[MAX_IN];
  for (int c = 0; c < MAX_IN; c++) inbuf[c] = mem + (size_t)(4 + c) * (size_t)block;
  const float *in[MAX_IN];
  int nin = (int)pdlang_num_inputs();
  if (nin < 0 || nin > MAX_IN) { fprintf(stderr, "pdlang_num_inputs() = %d\n", nin); return 2; }
  for (int c = 0; c < MAX_IN; c++) in[c] = inbuf[c];
  for (long done = 0; done < frames; done += block) {
    int n = frames - done < block ? (int)(frames - done) : block;
    g_frame = done;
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
      rc = pdlang_send(ctx, index[next], e->delay_ms, a, n);
      if (e->refused ? rc != 0 : !rc) {
        fprintf(stderr, "host: pdlang_send %s event %d (frame %ld, '%s%s')\n",
                e->refused ? "accepted the expected-refused" : "refused", next + 1, e->frame, e->refused ? "!" : "",
                e->name);
        return 3;
      }
    }
#ifdef HOST_GUI
    for (; gnext < ngev && gev[gnext].frame <= done; gnext++)
      if (gui_act(ctx, &gev[gnext], gindex[gnext], gnext)) return 3;
#endif
    if (nin > 0) {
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
  if (blocks) {
    for (int32_t i = 0; i < nblocks; i++) free(blocks[i]);
    free(blocks);
    free(heap_mem);
  } else {
    free(ctx);
  }
  free(mem);
  free(ev);
  free(index);
#ifdef HOST_GUI
  free(gev);
  free(gindex);
#endif
  return 0;
}
