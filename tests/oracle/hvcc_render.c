/* tests/oracle/hvcc_render.c: renders a patch with mainline hvcc's own C for the hvcc golden set.
 *
 * Usage: <exe> <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *
 * Linked with the C / C++ that hvcc generated for one patch (tests/oracle/hvcc_render.sh builds it), so the
 * patch is the one hvcc compiled; the arguments are those of tests/host.c. Same input and output format as
 * tests/host.c and tests/oracle/libpd_render.c: adc~ reads tests/input.h's two channels (any further channel
 * zero); the output is stereo float32 interleaved, hvcc's first two output channels (a channel the patch does not
 * have is zero, a third and later one is not written), and one "<ms>\t<name>: <text>" line per [print] message,
 * <ms> the message's timestamp and <text> hvcc's hv_msg_toString. <ms> is 1000 x the timestamp in samples / the
 * rate in double, as tests/host.c prints it: hvcc's own hv_samplesToMilliseconds rounds it to float, which moves
 * the third decimal from about 16 s on at 48 kHz (and earlier at 44.1 kHz), a host's printing and not a time of
 * the message. The patch runs in hv_processInline calls of 64
 * frames (Pd's tick), the input and output non-interleaved, as hvcc lays them out.
 *
 * Host events (tests/events.h): each is sent with hv_sendBangToReceiver / hv_sendFloatToReceiver before the
 * 64-frame call that starts at its frame. hvcc's context takes a message only for a receive it lists
 * (`[r NAME @hv_param]` or `@hv_event`, hv_getParameterInfo), so a name it does not list fails the render (exit 3).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "Heavy_heavy.h"
#include "events.h"
#include "input.h"

#define TICK 64

static FILE *g_trace;

static void print_hook(HeavyContextInterface *c, const char *name, const char *s, const HvMessage *m) {
  fprintf(g_trace, "%.3f\t%s: %s\n", 1000.0 * (double)hv_msg_getTimestamp(m) / hv_getSampleRate(c), name, s);
}

/* The hash of receive `name`, from hvcc's parameter list; exits 3 when hvcc does not list it. */
static hv_uint32_t receiver_hash(HeavyContextInterface *c, const char *name) {
  int n = hv_getParameterInfo(c, 0, NULL);
  for (int i = 0; i < n; i++) {
    HvParameterInfo info;
    hv_getParameterInfo(c, i, &info);
    if ((info.type == HV_PARAM_TYPE_PARAMETER_IN || info.type == HV_PARAM_TYPE_EVENT_IN) && strcmp(info.name, name) == 0)
      return info.hash;
  }
  fprintf(stderr, "hvcc_render: hvcc lists no receive named '%s' (only [r NAME @hv_param] or [r NAME @hv_event] "
          "takes a host event)\n", name);
  exit(3);
}

int main(int argc, char **argv) {
  if (argc != 5 && argc != 6) {
    fprintf(stderr, "usage: %s <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]\n", argv[0]);
    return 2;
  }
  double sr = atof(argv[3]);
  long frames = atol(argv[4]);
  int nev, next = 0;
  test_event *ev = test_events_read(argc == 6 ? argv[5] : NULL, &nev);
  FILE *out = fopen(argv[1], "wb");
  g_trace = fopen(argv[2], "w");
  if (!out || !g_trace) { fprintf(stderr, "cannot open output\n"); return 2; }
  HeavyContextInterface *c = hv_heavy_new(sr);
  if (!c) { fprintf(stderr, "hvcc_render: hv_heavy_new failed\n"); return 4; }
  hv_setPrintHook(c, &print_hook);
  hv_uint32_t *hash = malloc(((size_t)nev + 1) * sizeof *hash);
  if (!hash) { fprintf(stderr, "out of memory\n"); return 2; }
  for (int i = 0; i < nev; i++) hash[i] = receiver_hash(c, ev[i].name);
  int nin = hv_getNumInputChannels(c), nout = hv_getNumOutputChannels(c);
  int nch = nout > 2 ? nout : 2;
  float *in = calloc((size_t)(nin > 0 ? nin : 1) * TICK, sizeof(float));
  float *buf = calloc((size_t)nch * TICK, sizeof(float));
  float inter[2 * TICK];
  if (!in || !buf) { fprintf(stderr, "out of memory\n"); return 2; }
  for (long done = 0; done < frames; done += TICK) {
    for (; next < nev && ev[next].frame <= done; next++) {
      if (ev[next].bang) hv_sendBangToReceiver(c, hash[next]);
      else hv_sendFloatToReceiver(c, hash[next], ev[next].value);
    }
    for (int ch = 0; ch < nin; ch++)
      for (int i = 0; i < TICK; i++) in[ch * TICK + i] = ch < 2 ? test_input(done + i, ch) : 0.0f;
    memset(buf, 0, (size_t)nch * TICK * sizeof(float));
    hv_processInline(c, nin > 0 ? in : NULL, nout > 0 ? buf : NULL, TICK);
    long n = frames - done < TICK ? frames - done : TICK;
    for (long i = 0; i < n; i++) {
      inter[2 * i] = nout > 0 ? buf[i] : 0.0f;
      inter[2 * i + 1] = nout > 1 ? buf[TICK + i] : 0.0f;
    }
    fwrite(inter, sizeof(float), 2 * (size_t)n, out);
  }
  hv_heavy_free(c);
  fclose(out);
  fclose(g_trace);
  free(in);
  free(buf);
  free(hash);
  free(ev);
  return 0;
}
