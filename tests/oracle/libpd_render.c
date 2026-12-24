/* tests/oracle/libpd_render.c: renders a patch with vanilla Pd (libpd) for the golden set.
 *
 * Usage: <exe> [--host-block N [--in]] [--sends <name>[,<name>...]] <patch.pd> <out.f32> <out.trace> <sample rate>
 *        <frames> [<patch.events>]
 *
 * Same input and output format as tests/host.c: adc~ reads tests/input.h's two channels; the output is
 * stereo float32 interleaved, and one "<ms>\t<text>" line per console line, <ms> being Pd's logical time
 * when the line was posted. Host events (tests/events.h): each is sent with libpd_float / libpd_bang (a list:
 * libpd_finish_list; a msg: send_msg below, libpd_symbol / libpd_finish_message for a leading symbol) before the
 * tick that starts at its frame; a receive name no object binds fails the render (exit 3), as does a list or msg to
 * an hvcc receiver hash, an event with a delay or a msg with a bang among other atoms, which Pd has no meaning for.
 * A receive name led by a `$0` number (`1002-x`) names pdlang's numbering and is mapped to Pd's (map_dollar_zero).
 *
 * --host-block N (the golden of a derived `<row>-hb<N>` row whose patch has host events or input, tools/cases.py)
 * emulates a buffering libpd host whose blocks are N frames, any N from 1 up: each event is sent before the first
 * host block that starts at or after its frame, as tests/host.c --block N sends it. Without --in the host computes
 * ahead (tests/tools/pd_render_driver.c --host-block): per block it runs only the whole ticks still needed to cover the
 * block, so without events the output is the 64-frame render's. With --in (a patch with adc~) a tick needs its 64
 * input frames: it runs in the block that holds its last input frame, and the output is 64 frames late (64 frames of
 * silence first), the rule of a unit patch's staging (docs/STATE-ABI.md "Calls of any length"); an N that is a
 * multiple of 64 runs its ticks straight, without latency, as pdlang does.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "z_libpd.h"
#include "../events.h"
#include "../input.h"

#define TICK 64

static FILE *g_trace;
static char g_line[8192];
static size_t g_len;
static double g_ms;
static int g_errors;

static void quiet_hook(const char *s) { (void)s; }

static void print_hook(const char *s) {
  if (g_len == 0) g_ms = clock_gettimesince(0.0);
  size_t n = strlen(s);
  if (g_len + n >= sizeof g_line) n = sizeof g_line - 1 - g_len;
  memcpy(g_line + g_len, s, n);
  g_len += n;
  g_line[g_len] = '\0';
  if (g_len && g_line[g_len - 1] == '\n') {
    g_line[--g_len] = '\0';
    if (strstr(g_line, "couldn't create")) g_errors++;
    fprintf(g_trace, "%.3f\t%s\n", g_ms, g_line);
    g_len = 0;
  }
}

/* --sends <name>[,<name>...] (a patch with a HOST_SEND argument, rules.mk): libpd binds each name, as a libpd host
 * that listens to a send binds it, and each message Pd delivers to it is a trace line in the form tests/host.c --sends
 * prints pdlang_host_send's: "<ms>\tsend 0x<hash>: <floats>" (a bang ` bang`; any other atom as Pd writes it), the
 * hash hvcc's of the name (the hash of pdlang's type-5 entry for it). Pd binds the host's receiver after the patch's
 * receives, so it heads the name's bind list and gets each message first, as pdlang_host_send is called before the
 * in-patch receivers. */
#define MAX_SENDS 16
static char g_sendname[MAX_SENDS][128];
static int g_nsend;

/* hvcc's name hash (HvUtils.c hv_string_to_hash; crates/pdlang-control/src/control/prims.rs hv_hash_str). */
static unsigned hv_hash(const char *str) {
  const unsigned n = 0x5bd1e995;
  size_t len = strlen(str);
  unsigned x = (unsigned)len;
  const unsigned char *s = (const unsigned char *)str;
  while (len >= 4) {
    unsigned k = (unsigned)s[0] | (unsigned)s[1] << 8 | (unsigned)s[2] << 16 | (unsigned)s[3] << 24;
    k *= n;
    k ^= k >> 24;
    k *= n;
    x *= n;
    x ^= k;
    s += 4;
    len -= 4;
  }
  switch (len) {
    case 3: x ^= (unsigned)s[2] << 16; /* fall through */
    case 2: x ^= (unsigned)s[1] << 8;  /* fall through */
    case 1: x ^= (unsigned)s[0]; x *= n;
  }
  x ^= x >> 13;
  x *= n;
  x ^= x >> 15;
  return x;
}

static int is_send(const char *recv) {
  for (int i = 0; i < g_nsend; i++)
    if (strcmp(recv, g_sendname[i]) == 0) return 1;
  return 0;
}

static void send_head(const char *recv) {
  fprintf(g_trace, "%.3f\tsend 0x%08x:", clock_gettimesince(0.0), hv_hash(recv));
}

static void send_atoms(int argc, t_atom *argv) {
  for (int i = 0; i < argc; i++) {
    if (libpd_is_float(argv + i)) fprintf(g_trace, " %g", (double)libpd_get_float(argv + i));
    else if (libpd_is_symbol(argv + i)) fprintf(g_trace, " %s", libpd_get_symbol(argv + i));
  }
}

static void send_bang(const char *recv) {
  if (!is_send(recv)) return;
  send_head(recv);
  fputs(" bang\n", g_trace);
}

static void send_float(const char *recv, float f) {
  if (!is_send(recv)) return;
  send_head(recv);
  fprintf(g_trace, " %g\n", (double)f);
}

static void send_symbol(const char *recv, const char *sym) {
  if (!is_send(recv)) return;
  send_head(recv);
  fprintf(g_trace, " symbol %s\n", sym);
}

static void send_list(const char *recv, int argc, t_atom *argv) {
  if (!is_send(recv)) return;
  send_head(recv);
  send_atoms(argc, argv);
  fputc('\n', g_trace);
}

static void send_message(const char *recv, const char *msg, int argc, t_atom *argv) {
  if (!is_send(recv)) return;
  send_head(recv);
  fprintf(g_trace, " %s", msg);
  send_atoms(argc, argv);
  fputc('\n', g_trace);
}

/* Split "a,b" into g_sendname; 0 on success, 2 on an empty or too long name or too many names. */
static int parse_sends(const char *v) {
  while (*v) {
    const char *e = strchr(v, ',');
    size_t n = e ? (size_t)(e - v) : strlen(v);
    if (n == 0 || n >= sizeof g_sendname[0] || g_nsend == MAX_SENDS) return 2;
    memcpy(g_sendname[g_nsend], v, n);
    g_sendname[g_nsend++][n] = '\0';
    if (!e) break;
    v = e + 1;
    if (!*v) return 2;
  }
  return g_nsend ? 0 : 2;
}

static test_event *g_ev;
static int g_nev, g_next;

/* Send msg event e as Pd's host input takes its atoms (docs/DESIGN-host-abi.md section 2): a leading symbol S is the
 * selector, libpd_message(name, S, rest) (`symbol S2` alone: libpd_symbol); otherwise one bang is libpd_bang, one
 * float libpd_float, more atoms libpd_finish_list. Pd's message has no bang atom: a bang among other atoms is
 * refused (3). Otherwise libpd's result (0, or -1 for a name no object binds). */
static int send_msg(const test_event *e) {
  int first = 0;
  for (int i = 0; i < e->n; i++) {
    if (e->type[i] == TEST_ATOM_BANG && e->n > 1) {
      fprintf(stderr, "libpd_render: event %d (frame %ld): a bang atom inside a message of %d atoms, which only "
              "hvcc's API takes: a Pd message holds floats and symbols\n", g_next + 1, e->frame, e->n);
      return 3;
    }
  }
  if (e->type[0] == TEST_ATOM_SYMBOL) {
    if (e->n == 2 && strcmp(e->sym[0], "symbol") == 0 && e->type[1] == TEST_ATOM_SYMBOL)
      return libpd_symbol(e->name, e->sym[1]);
    first = 1;
  } else if (e->n == 1) {
    return e->type[0] == TEST_ATOM_BANG ? libpd_bang(e->name) : libpd_float(e->name, e->value[0]);
  }
  libpd_start_message(e->n - first);
  for (int i = first; i < e->n; i++) {
    if (e->type[i] == TEST_ATOM_FLOAT) libpd_add_float(e->value[i]);
    else libpd_add_symbol(e->sym[i]);
  }
  return first ? libpd_finish_message(e->name, e->sym[0]) : libpd_finish_list(e->name);
}

/* Name each event's `$0` receive as Pd numbers it. An events file names a `$0` receive as pdlang expands it, the
 * name a host finds in pdlang_param_info: `<N>-rest`, N the root canvas's 1001 or an abstraction instance's 1001 + k.
 * Pd counts the same canvases from its own root number (libpd_getdollarzero: other canvases libpd made before the
 * patch took the numbers below it), so a name whose prefix is a number 1001..1999 followed by `-` takes
 * N + root - 1001. */
static void map_dollar_zero(int root) {
  for (int i = 0; i < g_nev; i++) {
    char *name = g_ev[i].name, *end;
    long n = strtol(name, &end, 10);
    if (name[0] < '1' || name[0] > '9' || *end != '-' || n < 1001 || n > 1999) continue;
    char rest[200]; /* the name after its 4-digit number; the events reader keeps a name to 255 bytes */
    if (strlen(end) >= sizeof rest) {
      fprintf(stderr, "libpd_render: event %d: receive name '%s' too long to map\n", i + 1, name);
      exit(2);
    }
    snprintf(rest, sizeof rest, "%s", end);
    snprintf(name, sizeof g_ev[i].name, "%d%s", (int)n + root - 1001, rest);
  }
}

/* Send every event whose frame is at or before `done`; 0, or the exit code of a refused event. */
static int send_events(long done) {
  for (; g_next < g_nev && g_ev[g_next].frame <= done; g_next++) {
    test_event *e = &g_ev[g_next];
    if (e->refused) continue; /* expected refused by the host (tests/events.h `!<target>`): it reaches no receive */
    if (e->by_hash || e->delay_ms != 0) {
      fprintf(stderr, "libpd_render: event %d (frame %ld): %s, which only hvcc's API takes: Pd names a receive and "
              "sends at the tick\n", g_next + 1, e->frame,
              e->by_hash ? "a list to an hvcc receiver hash" : "an event with a delay");
      return 3;
    }
    int rc;
    if (e->kind == 3) {
      rc = send_msg(e);
      if (rc == 3) return 3;
    } else if (e->kind == 0) {
      rc = libpd_bang(e->name);
    } else if (e->kind == 1) {
      rc = libpd_float(e->name, e->value[0]);
    } else {
      libpd_start_message(e->n);
      for (int i = 0; i < e->n; i++) libpd_add_float(e->value[i]);
      rc = libpd_finish_list(e->name);
    }
    if (rc != 0) {
      fprintf(stderr, "libpd_render: no receive named '%s' in the patch (event %d, frame %ld)\n", e->name, g_next + 1,
              e->frame);
      return 3;
    }
  }
  return 0;
}

/* Run tick k (input frames 64 k ..) and store its output at frame `at` of the interleaved `all`. */
static void run_tick(long k, float *all, long at) {
  float in[TICK * 2];
  for (int i = 0; i < TICK; i++) { /* interleaved, as the output */
    in[2 * i] = test_input(k * TICK + i, 0);
    in[2 * i + 1] = test_input(k * TICK + i, 1);
  }
  libpd_process_float(1, in, all + 2 * at);
}

int main(int argc, char **argv) {
  long host = 0; /* 0: one tick a call, events before the tick */
  int late = 0;
  while (argc > 1 && strncmp(argv[1], "--", 2) == 0) {
    if (argc > 2 && strcmp(argv[1], "--host-block") == 0) {
      host = atol(argv[2]);
      if (host < 1) { fprintf(stderr, "libpd_render: --host-block %s: not a positive number\n", argv[2]); return 2; }
      argv[2] = argv[0];
      argv += 2;
      argc -= 2;
    } else if (strcmp(argv[1], "--in") == 0) {
      late = 1;
      argv[1] = argv[0];
      argv++;
      argc--;
    } else if (argc > 2 && strcmp(argv[1], "--sends") == 0) {
      if (parse_sends(argv[2])) { fprintf(stderr, "libpd_render: --sends %s: not send names\n", argv[2]); return 2; }
      argv[2] = argv[0];
      argv += 2;
      argc -= 2;
    } else {
      break;
    }
  }
  if ((argc != 6 && argc != 7) || (late && !host)) {
    fprintf(stderr, "usage: %s [--host-block N [--in]] [--sends <names>] <patch.pd> <out.f32> <out.trace> <sample rate> <frames> "
            "[<patch.events>]\n", argv[0]);
    return 2;
  }
  int sr = atoi(argv[4]);
  long frames = atol(argv[5]);
  g_ev = test_events_read(argc == 7 ? argv[6] : NULL, &g_nev);
  g_trace = fopen(argv[3], "w");
  FILE *out = fopen(argv[2], "wb");
  if (!out || !g_trace) { fprintf(stderr, "cannot open output\n"); return 2; }
  libpd_set_printhook(quiet_hook); /* libpd's start-up banner is not part of the trace */
  libpd_init();
  libpd_set_printhook(print_hook);
  libpd_init_audio(2, 2, sr);
  char dir[4096], base[1024];
  const char *slash = strrchr(argv[1], '/');
  if (slash) {
    snprintf(dir, sizeof dir, "%.*s", (int)(slash - argv[1]), argv[1]);
    snprintf(base, sizeof base, "%s", slash + 1);
  } else {
    snprintf(dir, sizeof dir, ".");
    snprintf(base, sizeof base, "%s", argv[1]);
  }
  libpd_start_message(1);
  libpd_add_float(1.0f);
  libpd_finish_message("pd", "dsp");
  void *patch = libpd_openfile(base, dir);
  if (!patch) { fprintf(stderr, "cannot open %s\n", argv[1]); return 4; }
  map_dollar_zero(libpd_getdollarzero(patch));
  if (g_nsend) {
    libpd_set_banghook(send_bang);
    libpd_set_floathook(send_float);
    libpd_set_symbolhook(send_symbol);
    libpd_set_listhook(send_list);
    libpd_set_messagehook(send_message);
    for (int i = 0; i < g_nsend; i++) libpd_bind(g_sendname[i]);
  }
  /* The whole render, interleaved: every tick that covers `frames`, one more for the late host's delay. */
  long ticks = (frames + TICK - 1) / TICK;
  float *all = calloc((size_t)(ticks + 1) * TICK * 2, sizeof(float));
  if (!all) { fprintf(stderr, "out of memory\n"); return 2; }
  int rc = 0;
  if (!host) {
    for (long k = 0; k < ticks && !rc; k++) {
      rc = send_events(k * TICK);
      if (!rc) run_tick(k, all, k * TICK);
    }
  } else {
    int straight = !late || host % TICK == 0;
    long run = 0; /* ticks run */
    for (long done = 0; done < frames && !rc; done += host) {
      long end = done + host < frames ? done + host : frames;
      rc = send_events(done);
      if (straight) {
        /* The ticks the block needs: those that start before its end. */
        for (; !rc && run < ticks && run * TICK < end; run++) run_tick(run, all, run * TICK);
      } else {
        /* The ticks whose last input frame is in the block, each output 64 frames late. */
        for (; !rc && run < ticks && run * TICK + TICK <= end; run++) run_tick(run, all, run * TICK + TICK);
      }
    }
  }
  if (!rc) fwrite(all, sizeof(float), 2 * (size_t)frames, out);
  libpd_closefile(patch);
  fclose(out);
  fclose(g_trace);
  free(all);
  free(g_ev);
  if (rc) return rc;
  if (g_errors) { fprintf(stderr, "%d objects could not be created\n", g_errors); return 5; }
  return 0;
}
