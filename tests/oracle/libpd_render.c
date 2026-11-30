/* tests/oracle/libpd_render.c: renders a patch with vanilla Pd (libpd) for the golden set.
 *
 * Usage: <exe> [--host-block N [--in]] <patch.pd> <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *
 * Same input and output format as tests/host.c: adc~ reads tests/input.h's two channels; the output is
 * stereo float32 interleaved, and one "<ms>\t<text>" line per console line, <ms> being Pd's logical time
 * when the line was posted. Host events (tests/events.h): each is sent with libpd_float / libpd_bang (a list:
 * libpd_finish_list) before the tick that starts at its frame; a receive name no object binds fails the render
 * (exit 3), as does a list to an hvcc receiver hash or an event with a delay, which Pd has no meaning for.
 *
 * --host-block N (the golden of a derived `<row>-hb<N>` row whose patch has host events or input, tools/cases.py)
 * emulates a buffering libpd host whose blocks are N frames, any N from 1 up: each event is sent before the first
 * host block that starts at or after its frame, as tests/host.c --block N sends it. Without --in the host computes
 * ahead (harness/pd_render_driver.c --host-block): per block it runs only the whole ticks still needed to cover the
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

static test_event *g_ev;
static int g_nev, g_next;

/* Send every event whose frame is at or before `done`; 0, or the exit code of a refused event. */
static int send_events(long done) {
  for (; g_next < g_nev && g_ev[g_next].frame <= done; g_next++) {
    test_event *e = &g_ev[g_next];
    if (e->by_hash || e->delay_ms != 0) {
      fprintf(stderr, "libpd_render: event %d (frame %ld): %s, which only hvcc's API takes: Pd names a receive and "
              "sends at the tick\n", g_next + 1, e->frame,
              e->by_hash ? "a list to an hvcc receiver hash" : "an event with a delay");
      return 3;
    }
    int rc;
    if (e->kind == 0) {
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
    } else {
      break;
    }
  }
  if ((argc != 6 && argc != 7) || (late && !host)) {
    fprintf(stderr, "usage: %s [--host-block N [--in]] <patch.pd> <out.f32> <out.trace> <sample rate> <frames> "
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
