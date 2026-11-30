/* tests/oracle/libpd_render.c: renders a patch with vanilla Pd (libpd) for the golden set.
 *
 * Usage: <exe> <patch.pd> <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *
 * Same input and output format as tests/host.c: adc~ reads tests/input.h's two channels; the output is
 * stereo float32 interleaved, and one "<ms>\t<text>" line per console line, <ms> being Pd's logical time
 * when the line was posted. Host events (tests/events.h): each is sent with libpd_float / libpd_bang (a list:
 * libpd_finish_list) before the tick that starts at its frame; a receive name no object binds fails the render
 * (exit 3), as does a list to an hvcc receiver hash or an event with a delay, which Pd has no meaning for.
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

int main(int argc, char **argv) {
  if (argc != 6 && argc != 7) {
    fprintf(stderr, "usage: %s <patch.pd> <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]\n", argv[0]);
    return 2;
  }
  int sr = atoi(argv[4]);
  long frames = atol(argv[5]);
  int nev, next = 0;
  test_event *ev = test_events_read(argc == 7 ? argv[6] : NULL, &nev);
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
  float in[TICK * 2], buf[TICK * 2];
  for (long done = 0; done < frames; done += TICK) {
    for (; next < nev && ev[next].frame <= done; next++) {
      if (ev[next].by_hash || ev[next].delay_ms != 0) {
        fprintf(stderr, "libpd_render: event %d (frame %ld): %s, which only hvcc's API takes: Pd names a receive and "
                "sends at the tick\n", next + 1, ev[next].frame,
                ev[next].by_hash ? "a list to an hvcc receiver hash" : "an event with a delay");
        return 3;
      }
      int rc;
      if (ev[next].kind == 0) {
        rc = libpd_bang(ev[next].name);
      } else if (ev[next].kind == 1) {
        rc = libpd_float(ev[next].name, ev[next].value[0]);
      } else {
        libpd_start_message(ev[next].n);
        for (int i = 0; i < ev[next].n; i++) libpd_add_float(ev[next].value[i]);
        rc = libpd_finish_list(ev[next].name);
      }
      if (rc != 0) {
        fprintf(stderr, "libpd_render: no receive named '%s' in the patch (event %d, frame %ld)\n", ev[next].name,
                next + 1, ev[next].frame);
        return 3;
      }
    }
    for (int i = 0; i < TICK; i++) { /* interleaved, as the output */
      in[2 * i] = test_input(done + i, 0);
      in[2 * i + 1] = test_input(done + i, 1);
    }
    libpd_process_float(1, in, buf);
    long n = frames - done < TICK ? frames - done : TICK;
    fwrite(buf, sizeof(float), 2 * (size_t)n, out);
  }
  libpd_closefile(patch);
  fclose(out);
  fclose(g_trace);
  free(ev);
  if (g_errors) { fprintf(stderr, "%d objects could not be created\n", g_errors); return 5; }
  return 0;
}
