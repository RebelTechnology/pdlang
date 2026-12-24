/*
 * A vanilla Pd (libpd) render driver WITH audio input, for the OWL library patches.
 * Adapted from tests/tools/pd_render_driver.c (same output format, same event timing), which only renders input-less
 * patches. Run by tests/tools/plibpd.py.
 *
 * Usage: pd_io_driver <patch.pd> <out.f32> <sr> <blockSize> <numBlocks> <nOut> <nIn> <input.f32|-> <events|-> <hostBlock>
 *   input.f32  raw little-endian f32: N samples of channel 0, then N of channel 1 (N = file size / 8), as
 *              tests/tools/param_vectors.py's adc_input.f32; frames past N are 0 (as pdlang_param_shim.c's `in` lines).
 *              Channels >= 2 are 0.
 *   events     one per line, sent at the start of the host block holding <sample>, in file order:
 *                <sample> float <recv> <v> | bang <recv> | note <ch> <pitch> <vel> | ctl <ch> <cc> <val>
 *                | bend <ch> <v 0..16383> | pgm <ch> <v> | touch <ch> <v> | polytouch <ch> <pitch> <v>
 *              (bend is sent as libpd_pitchbend(ch, v - 8192): Pd's bendin then reports v, its 0..16383 range.)
 * Output: per block of blockSize frames, channel-major. Console lines to stderr as "pd_print: ", each preceded by
 * "pd_time: ms=<logical time>". OK line on stdout as pd_render_driver.c.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "z_libpd.h"

#define PD_TICK 64

static int g_create_errors = 0, g_line_start = 1;

static void print_hook(const char *s) {
  if (g_line_start) fprintf(stderr, "pd_time: ms=%.9f\n", clock_gettimesince(0.0));
  if (*s) g_line_start = s[strlen(s) - 1] == '\n';
  fprintf(stderr, "pd_print: %s", s);
  if (strstr(s, "couldn't create") != NULL) g_create_errors++;
}

/* Host-output hooks for the bound names (argv[11..]): "pd_send: ms=<logical time> <recv>: <floats|bang>". */
static void float_hook(const char *recv, float x) {
  fprintf(stderr, "pd_send: ms=%.9f %s: %g\n", clock_gettimesince(0.0), recv, x);
}
static void bang_hook(const char *recv) {
  fprintf(stderr, "pd_send: ms=%.9f %s: bang\n", clock_gettimesince(0.0), recv);
}
static void list_hook(const char *recv, int argc, t_atom *argv) {
  fprintf(stderr, "pd_send: ms=%.9f %s:", clock_gettimesince(0.0), recv);
  for (int i = 0; i < argc; ++i) {
    if (libpd_is_float(argv + i)) fprintf(stderr, " %g", libpd_get_float(argv + i));
    else fprintf(stderr, " %s", libpd_get_symbol(argv + i));
  }
  fprintf(stderr, "\n");
}

typedef struct {
  long sample;
  char kind[16];
  char recv[256];
  float v;
  int a, b, c;
} ev_t;

static long read_events(const char *path, ev_t **out) {
  FILE *f = fopen(path, "r");
  if (!f) { fprintf(stderr, "cannot open events %s\n", path); return -1; }
  long n = 0, cap = 64;
  ev_t *ev = (ev_t *)malloc((size_t)cap * sizeof *ev);
  char line[1024];
  while (ev && fgets(line, sizeof line, f)) {
    char *h = strchr(line, '#');
    if (h) *h = '\0';
    if (strspn(line, " \t\r\n") == strlen(line)) continue;
    if (n == cap) { cap *= 2; ev = (ev_t *)realloc(ev, (size_t)cap * sizeof *ev); if (!ev) break; }
    ev_t *e = &ev[n];
    memset(e, 0, sizeof *e);
    int used = 0;
    if (sscanf(line, " %ld %15s %n", &e->sample, e->kind, &used) < 2) { fprintf(stderr, "bad event: %s", line); return -1; }
    const char *r = line + used;
    int ok;
    if (!strcmp(e->kind, "float")) ok = sscanf(r, "%255s %f", e->recv, &e->v) == 2;
    else if (!strcmp(e->kind, "bang")) ok = sscanf(r, "%255s", e->recv) == 1;
    else if (!strcmp(e->kind, "note") || !strcmp(e->kind, "ctl") || !strcmp(e->kind, "polytouch"))
      ok = sscanf(r, "%d %d %d", &e->a, &e->b, &e->c) == 3;
    else if (!strcmp(e->kind, "bend") || !strcmp(e->kind, "pgm") || !strcmp(e->kind, "touch"))
      ok = sscanf(r, "%d %d", &e->a, &e->b) == 2;
    else ok = 0;
    if (!ok) { fprintf(stderr, "bad event: %s", line); return -1; }
    ++n;
  }
  fclose(f);
  if (!ev) return -1;
  for (long i = 1; i < n; ++i) { /* stable sort by sample */
    ev_t t = ev[i];
    long j = i;
    while (j > 0 && ev[j - 1].sample > t.sample) { ev[j] = ev[j - 1]; --j; }
    ev[j] = t;
  }
  *out = ev;
  return n;
}

static int send_ev(const ev_t *e) {
  if (!strcmp(e->kind, "float")) return libpd_float(e->recv, e->v);
  if (!strcmp(e->kind, "bang")) return libpd_bang(e->recv);
  if (!strcmp(e->kind, "note")) return libpd_noteon(e->a, e->b, e->c);
  if (!strcmp(e->kind, "ctl")) return libpd_controlchange(e->a, e->b, e->c);
  if (!strcmp(e->kind, "bend")) return libpd_pitchbend(e->a, e->b - 8192);
  if (!strcmp(e->kind, "pgm")) return libpd_programchange(e->a, e->b);
  if (!strcmp(e->kind, "touch")) return libpd_aftertouch(e->a, e->b);
  return libpd_polyaftertouch(e->a, e->b, e->c);
}

int main(int argc, const char *argv[]) {
  if (argc < 11) {
    fprintf(stderr, "usage: %s <patch.pd> <out.f32> <sr> <bs> <nblk> <nOut> <nIn> <input.f32|-> <events|-> <hostBlock> [bind...]\n", argv[0]);
    return 2;
  }
  const char *patchPath = argv[1], *outputPath = argv[2];
  const int sr = atoi(argv[3]), bs = atoi(argv[4]), nblk = atoi(argv[5]), nOut = atoi(argv[6]), nIn = atoi(argv[7]);
  const long hostBlock = atol(argv[10]);
  if (sr <= 0 || bs <= 0 || nblk <= 0 || nOut <= 0 || nIn < 0 || hostBlock <= 0) { fprintf(stderr, "bad geometry\n"); return 2; }
  float *inData = NULL;
  long inN = 0;
  if (strcmp(argv[8], "-")) {
    FILE *f = fopen(argv[8], "rb");
    if (!f) { fprintf(stderr, "cannot open input %s\n", argv[8]); return 2; }
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    fseek(f, 0, SEEK_SET);
    inN = sz / 8;
    inData = (float *)malloc((size_t)sz);
    if (!inData || fread(inData, 1, (size_t)sz, f) != (size_t)sz) { fprintf(stderr, "short input read\n"); return 2; }
    fclose(f);
  }
  ev_t *events = NULL;
  long nEv = 0;
  if (strcmp(argv[9], "-") && (nEv = read_events(argv[9], &events)) < 0) return 2;

  char dir[4096], base[1024];
  const char *slash = strrchr(patchPath, '/');
  if (!slash || (size_t)(slash - patchPath) >= sizeof dir || strlen(slash + 1) >= sizeof base) { fprintf(stderr, "bad path\n"); return 2; }
  memcpy(dir, patchPath, (size_t)(slash - patchPath));
  dir[slash - patchPath] = '\0';
  strcpy(base, slash + 1);

  libpd_set_printhook(print_hook);
  libpd_set_floathook(float_hook);
  libpd_set_banghook(bang_hook);
  libpd_set_listhook(list_hook);
  if (libpd_init() != 0 || libpd_blocksize() != PD_TICK) { fprintf(stderr, "libpd_init failed\n"); return 3; }
  for (int i = 11; i < argc; ++i) /* the host-output names (`s NAME @owl`): their messages are printed */
    if (!libpd_bind(argv[i])) { fprintf(stderr, "libpd_bind %s failed\n", argv[i]); return 3; }
  if (libpd_init_audio(nIn, nOut, sr) != 0) { fprintf(stderr, "libpd_init_audio failed\n"); return 3; }
  libpd_start_message(1);
  libpd_add_float(1.0f);
  libpd_finish_message("pd", "dsp");
  void *patch = libpd_openfile(base, dir);
  if (!patch) { fprintf(stderr, "libpd_openfile failed: %s in %s\n", base, dir); return 4; }

  const long total = (long)bs * nblk, ticks = (total + PD_TICK - 1) / PD_TICK, frames = ticks * PD_TICK;
  float *outI = (float *)calloc((size_t)frames * nOut, sizeof(float));
  float *inI = (float *)calloc((size_t)frames * (nIn > 0 ? nIn : 1), sizeof(float)); /* interleaved, as libpd reads */
  if (!outI || !inI) return 7;
  for (long i = 0; i < frames && i < inN; ++i)
    for (int c = 0; c < nIn && c < 2; ++c) inI[(size_t)i * nIn + c] = inData[(size_t)c * inN + i];

  long k = 0, done = 0;
  for (long n0 = 0; n0 < total; n0 += hostBlock) {
    const long end = n0 + hostBlock < total ? n0 + hostBlock : total;
    while (k < nEv && events[k].sample < end) {
      if (send_ev(&events[k]) != 0) fprintf(stderr, "event at sample %ld (%s %s): libpd send failed\n", events[k].sample, events[k].kind, events[k].recv);
      ++k;
    }
    const long need = (end + PD_TICK - 1) / PD_TICK - done;
    if (need > 0) {
      if (libpd_process_float((int)need, inI + (size_t)done * PD_TICK * (nIn > 0 ? nIn : 1), outI + (size_t)done * PD_TICK * nOut) != 0) {
        fprintf(stderr, "libpd_process_float failed\n");
        return 5;
      }
      done += need;
    }
  }
  if (k < nEv) fprintf(stderr, "%ld events past the end not sent\n", nEv - k);

  FILE *f = fopen(outputPath, "wb");
  if (!f) return 6;
  float *blk = (float *)malloc((size_t)bs * nOut * sizeof(float));
  long written = 0;
  for (int b = 0; b < nblk; ++b) {
    for (int ch = 0; ch < nOut; ++ch)
      for (int i = 0; i < bs; ++i) blk[(size_t)ch * bs + i] = outI[((size_t)b * bs + i) * nOut + ch];
    written += (long)fwrite(blk, sizeof(float), (size_t)nOut * bs, f);
  }
  fclose(f);
  libpd_closefile(patch);
  if (written != (long)nOut * total) { fprintf(stderr, "short write\n"); return 9; }
  printf("OK channels=%d blockSize=%d numBlocks=%d samples=%ld ticks=%ld create_errors=%d\n", nOut, bs, nblk, written, ticks, g_create_errors);
  return 0;
}
