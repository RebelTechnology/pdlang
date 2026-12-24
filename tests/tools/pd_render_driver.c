/*
 * pdlang parity-harness render driver for VANILLA Pd (libpd).
 *
 * Sibling of tests/tools/render_driver.c (the hvcc driver). Opens a .pd patch with
 * libpd, turns DSP on, renders in libpd's 64-frame ticks until the requested
 * total sample count is covered, and writes the SAME raw .f32 candidate format
 * as render_driver.c: little-endian float32, per block of <blockSize> frames,
 * channel-major ([ch0 block][ch1 block]...), <numBlocks> blocks.
 *
 * Usage: pd_render_driver <patch.pd> <out.f32> <sampleRate> <blockSize> <numBlocks> <numOutChannels>
 *
 * Geometry: total frames = blockSize * numBlocks (a corpus row's @geom sr:bs:nblk).
 * libpd renders ceil(total / 64) ticks; the frames past `total` in the last tick
 * are dropped (alignment on total samples, docs/RESEARCH-vanilla-pd-validation.md
 * section 2). The patch must have no signal inputs (as for render_driver.c).
 *
 * Pd's console lines go to stderr prefixed "pd_print: ". A line that reports an
 * object Pd could not create is counted; the count is in the OK line
 * (`create_errors=N`) so the caller can refuse to score such a render.
 *
 * Host events (docs/RESEARCH-pd-host-timing.md). Optional trailing options:
 *   --events FILE     one event per line, `#` comments and blank lines ignored:
 *                       <sample> float <receiver> <value>   libpd_float
 *                       <sample> bang <receiver>            libpd_bang
 *                       <sample> note <ch> <pitch> <vel>    libpd_noteon   (ch 0-based, as libpd; notein reports ch+1)
 *                       <sample> ctl <ch> <cc> <val>        libpd_controlchange
 *                     <sample> counts frames from 0. An event is sent at the start of the host block that
 *                     holds <sample>, before that block's libpd_process_float call; events of one block go
 *                     in file order.
 *   --host-block N    host block of N frames (default 64). For N a multiple of 64 the driver calls
 *                     libpd_process_float(N / 64, ...) per block (the last block may be shorter), as a host
 *                     does. Any other N emulates a buffering libpd host (e.g. OWL's 32 or 37): per block it
 *                     computes only the whole 64-frame ticks still needed to cover the block.
 * With either option, every console line (its first print-hook chunk) is preceded by a stderr line
 * "pd_time: ms=<clock_gettimesince(0)>" (Pd's logical time when the print ran). Without them no
 * pd_time line is printed.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "z_libpd.h"

#define PD_TICK 64 /* libpd_blocksize(): DEFDACBLKSIZE */

static int g_create_errors = 0;
static int g_print_time = 0;

static int g_line_start = 1; /* the next print chunk starts a console line */

static void print_hook(const char *s) {
  if (g_print_time && g_line_start) fprintf(stderr, "pd_time: ms=%.9f\n", clock_gettimesince(0.0));
  if (*s) g_line_start = s[strlen(s) - 1] == '\n';
  fprintf(stderr, "pd_print: %s", s);
  if (strstr(s, "couldn't create") != NULL) g_create_errors++;
}

typedef struct {
  long sample;
  int kind; /* 0 float, 1 bang, 2 note, 3 ctl */
  char recv[256];
  float value;
  int a, b, c;
} event_t;

/* Parse the events file; returns the count (>= 0) or -1 with a message on stderr. */
static long read_events(const char *path, event_t **out) {
  FILE *f = fopen(path, "r");
  if (!f) { fprintf(stderr, "cannot open events file %s\n", path); return -1; }
  long n = 0, cap = 16, lineno = 0;
  event_t *ev = (event_t *) malloc((size_t) cap * sizeof *ev);
  char line[1024];
  while (ev && fgets(line, sizeof line, f)) {
    ++lineno;
    char *h = strchr(line, '#');
    if (h) *h = '\0';
    char kind[16];
    long smp;
    int used = 0;
    if (sscanf(line, " %ld %15s %n", &smp, kind, &used) < 2) {
      if (strspn(line, " \t\r\n") == strlen(line)) continue; /* blank */
      fprintf(stderr, "%s:%ld: bad event line\n", path, lineno); free(ev); fclose(f); return -1;
    }
    if (n == cap) { cap *= 2; event_t *g = (event_t *) realloc(ev, (size_t) cap * sizeof *ev); if (!g) break; ev = g; }
    event_t *e = &ev[n];
    memset(e, 0, sizeof *e);
    e->sample = smp;
    const char *rest = line + used;
    char tail[8];
    int ok = 0;
    if (!strcmp(kind, "float")) { e->kind = 0; ok = sscanf(rest, "%255s %f %7s", e->recv, &e->value, tail) == 2; }
    else if (!strcmp(kind, "bang")) { e->kind = 1; ok = sscanf(rest, "%255s %7s", e->recv, tail) == 1; }
    else if (!strcmp(kind, "note")) { e->kind = 2; ok = sscanf(rest, "%d %d %d %7s", &e->a, &e->b, &e->c, tail) == 3; }
    else if (!strcmp(kind, "ctl")) { e->kind = 3; ok = sscanf(rest, "%d %d %d %7s", &e->a, &e->b, &e->c, tail) == 3; }
    if (!ok || smp < 0) {
      fprintf(stderr, "%s:%ld: bad event line\n", path, lineno); free(ev); fclose(f); return -1;
    }
    ++n;
  }
  fclose(f);
  if (!ev) { fprintf(stderr, "out of memory\n"); return -1; }
  /* stable insertion sort by sample (file order within a sample) */
  for (long i = 1; i < n; ++i) {
    event_t t = ev[i];
    long j = i;
    while (j > 0 && ev[j - 1].sample > t.sample) { ev[j] = ev[j - 1]; --j; }
    ev[j] = t;
  }
  *out = ev;
  return n;
}

static int send_event(const event_t *e) {
  switch (e->kind) {
    case 0: return libpd_float(e->recv, e->value);
    case 1: return libpd_bang(e->recv);
    case 2: return libpd_noteon(e->a, e->b, e->c);
    default: return libpd_controlchange(e->a, e->b, e->c);
  }
}

int main(int argc, const char *argv[]) {
  if (argc < 7) {
    fprintf(stderr, "usage: %s <patch.pd> <out.f32> <sampleRate> <blockSize> <numBlocks> <numOutChannels>"
            " [--events FILE] [--host-block N]\n", argv[0]);
    return 2;
  }
  const char *eventsPath = NULL;
  long hostBlock = PD_TICK;
  for (int i = 7; i < argc; ++i) {
    if (!strcmp(argv[i], "--events") && i + 1 < argc) { eventsPath = argv[++i]; g_print_time = 1; }
    else if (!strcmp(argv[i], "--host-block") && i + 1 < argc) { hostBlock = atol(argv[++i]); g_print_time = 1; }
    else { fprintf(stderr, "unknown or incomplete option %s\n", argv[i]); return 2; }
  }
  if (hostBlock <= 0) {
    fprintf(stderr, "--host-block %ld: must be positive\n", hostBlock);
    return 2;
  }
  event_t *events = NULL;
  long nEvents = 0;
  if (eventsPath && (nEvents = read_events(eventsPath, &events)) < 0) return 2;
  const char *patchPath  = argv[1];
  const char *outputPath = argv[2];
  const int sampleRate   = atoi(argv[3]);
  const int blockSize    = atoi(argv[4]);
  const int numBlocks    = atoi(argv[5]);
  const int nOut         = atoi(argv[6]);
  if (sampleRate <= 0 || blockSize <= 0 || numBlocks <= 0 || nOut <= 0) {
    fprintf(stderr, "bad geometry sr=%d bs=%d nblk=%d nout=%d\n", sampleRate, blockSize, numBlocks, nOut);
    return 2;
  }

  /* split the patch path into directory + file name (libpd_openfile takes both) */
  char dir[4096], base[1024];
  const char *slash = strrchr(patchPath, '/');
  if (slash) {
    size_t n = (size_t)(slash - patchPath);
    if (n >= sizeof dir || strlen(slash + 1) >= sizeof base) { fprintf(stderr, "path too long\n"); return 2; }
    memcpy(dir, patchPath, n); dir[n] = '\0';
    if (n == 0) strcpy(dir, "/");
    strcpy(base, slash + 1);
  } else {
    if (strlen(patchPath) >= sizeof base) { fprintf(stderr, "path too long\n"); return 2; }
    strcpy(dir, ".");
    strcpy(base, patchPath);
  }

  libpd_set_printhook(print_hook);
  if (libpd_init() != 0) { fprintf(stderr, "libpd_init failed\n"); return 3; }
  if (libpd_blocksize() != PD_TICK) { fprintf(stderr, "unexpected libpd block size %d\n", libpd_blocksize()); return 3; }
  if (libpd_init_audio(0, nOut, sampleRate) != 0) { fprintf(stderr, "libpd_init_audio failed\n"); return 3; }

  /* [; pd dsp 1( */
  libpd_start_message(1);
  libpd_add_float(1.0f);
  libpd_finish_message("pd", "dsp");

  void *patch = libpd_openfile(base, dir);
  if (!patch) { fprintf(stderr, "libpd_openfile failed: %s in %s\n", base, dir); return 4; }

  const long total = (long) blockSize * numBlocks;         /* frames per channel */
  const long ticks = (total + PD_TICK - 1) / PD_TICK;
  const long frames = ticks * PD_TICK;
  float *inter = (float *) calloc((size_t) frames * nOut, sizeof(float)); /* interleaved, as libpd writes */
  float dummyIn[PD_TICK];                                   /* 0 input channels: never read */
  if (!inter) { libpd_closefile(patch); return 7; }

  /* Host blocks [n0, n0 + hostBlock): the host sends the block's events, then computes the ticks it still
   * needs to cover the block (a buffering host: with hostBlock a multiple of 64 that is exactly hostBlock / 64
   * ticks per call; otherwise 0, 1 or more whole ticks, the output past the block kept for the next one). */
  long nextEvent = 0, done = 0; /* ticks computed so far */
  for (long n0 = 0; n0 < total; n0 += hostBlock) {
    const long end = n0 + hostBlock < total ? n0 + hostBlock : total;
    while (nextEvent < nEvents && events[nextEvent].sample < end) {
      if (send_event(&events[nextEvent]) != 0)
        fprintf(stderr, "event at sample %ld: libpd send failed (no such receiver or bad value)\n",
                events[nextEvent].sample);
      ++nextEvent;
    }
    const long need = (end + PD_TICK - 1) / PD_TICK - done;
    if (need > 0 && libpd_process_float((int) need, dummyIn, inter + (size_t) done * PD_TICK * nOut) != 0) {
      fprintf(stderr, "libpd_process_float failed at tick %ld\n", done);
      free(inter); libpd_closefile(patch); return 5;
    }
    if (need > 0) done += need;
  }
  if (nextEvent < nEvents)
    fprintf(stderr, "%ld events past the render end not sent\n", nEvents - nextEvent);
  free(events);

  FILE *f = fopen(outputPath, "wb");
  if (!f) { fprintf(stderr, "cannot open %s\n", outputPath); free(inter); libpd_closefile(patch); return 6; }
  float *blk = (float *) malloc((size_t) blockSize * nOut * sizeof(float));
  if (!blk) { fclose(f); free(inter); libpd_closefile(patch); return 7; }
  long written = 0;
  for (int b = 0; b < numBlocks; ++b) {
    /* de-interleave one block into render_driver.c's channel-major layout */
    for (int ch = 0; ch < nOut; ++ch)
      for (int i = 0; i < blockSize; ++i)
        blk[(size_t) ch * blockSize + i] = inter[((size_t) b * blockSize + i) * nOut + ch];
    size_t n = (size_t) nOut * blockSize;
    if (fwrite(blk, sizeof(float), n, f) != n) {
      fprintf(stderr, "short write\n");
      free(blk); fclose(f); free(inter); libpd_closefile(patch); return 8;
    }
    written += (long) n;
  }
  free(blk);
  fclose(f);
  free(inter);
  libpd_closefile(patch);

  /* equal-work assertion: exactly nOut * blockSize * numBlocks samples */
  if (written != (long) nOut * total) {
    fprintf(stderr, "sample count %ld != expected %ld\n", written, (long) nOut * total);
    return 9;
  }
  printf("OK channels=%d blockSize=%d numBlocks=%d samples=%ld ticks=%ld create_errors=%d\n",
         nOut, blockSize, numBlocks, written, ticks, g_create_errors);
  return 0;
}
