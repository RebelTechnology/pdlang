/* tests/oracle/hvcc_render.c: renders a patch with mainline hvcc's own C for the hvcc golden set.
 *
 * Usage: <exe> [--sends] <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *        <exe> --info <out.info> <sample rate>   (built with -DHVCC_RENDER_INFO: the descriptor, write_info below)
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
 * Host events (tests/events.h): each is sent with hv_sendBangToReceiver / hv_sendFloatToReceiver (a list, or a
 * bang or float with a delay: with hv_sendMessageToReceiver, its values and its delay; a msg of one atom and no
 * delay with hv_sendSymbolToReceiver / hv_sendBangToReceiver / hv_sendFloatToReceiver, any other msg as an HvMessage
 * whose element i is atom i, typed, with its delay: hvcc has no selector) before the 64-frame call that starts at its frame. hvcc's
 * context takes a message only for a receive it lists (`[r NAME @hv_param]` or `@hv_event`, hv_getParameterInfo),
 * so a name it does not list fails the render (exit 3); a list to a receiver hash goes to that hash unchecked, as
 * hvcc's own tests/src/test_midi.cpp sends to HV_HASH_NOTEIN and the other MIDI receivers (a hash no receiver of
 * the patch has is dropped by hvcc). The context is made with the pool and queue sizes test_midi.cpp gives it
 * (hv_heavy_new_with_options 10, 11, 0): the input queue holds every message sent before a call (test_midi.cpp's
 * 164 at frame 0; hv_heavy_new's 2 KB holds a few dozen), and no output queue, so a send hook runs at the dispatch.
 *
 * --sends (the golden's -sends qualifier, tests/oracle/hvcc_render.sh): hvcc's send hook (every extern send: a MIDI
 * output object, an `s NAME @hv_param`) also writes a trace line, "<ms>\tsend 0x<hash>: <atoms>" (%08x; a float
 * %g, a bang `bang`, a symbol its text), as tests/host.c prints pdlang_host_send. Without it no hook is set.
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

static void send_hook(HeavyContextInterface *c, const char *name, hv_uint32_t hash, const HvMessage *m) {
  (void)name;
  fprintf(g_trace, "%.3f\tsend 0x%08x:", 1000.0 * (double)hv_msg_getTimestamp(m) / hv_getSampleRate(c), (unsigned)hash);
  for (int i = 0; i < (int)hv_msg_getNumElements(m); i++) {
    if (hv_msg_isFloat(m, i)) fprintf(g_trace, " %g", (double)hv_msg_getFloat(m, i));
    else if (hv_msg_isBang(m, i)) fputs(" bang", g_trace);
    else if (hv_msg_isSymbol(m, i)) fprintf(g_trace, " %s", hv_msg_getSymbol(m, i));
    else fputs(" ?", g_trace);
  }
  fputc('\n', g_trace);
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

#ifdef HVCC_RENDER_INFO
#include <stdint.h>
#include "param_meta.h"

static uint32_t f32_bits(float f) {
  uint32_t u;
  memcpy(&u, &f, sizeof u);
  return u;
}

static void info_line(FILE *f, int i, const char *name, uint32_t hash, int type, float mn, float mx, float d,
                      const char *raw, const char *vt) {
  fprintf(f, "param %d %s hash=0x%08X type=%d min=0x%08X max=0x%08X def=0x%08X raw=%s vtype=%s\n", i, name,
          (unsigned)hash, type, (unsigned)f32_bits(mn), (unsigned)f32_bits(mx), (unsigned)f32_bits(d), raw, vt);
}

/* --info <file>: the patch's host-parameter descriptor as tests/tools/param_hv_main.c's `info` prints it, in the line
 * format of pdlang's pdlang_param_info (`param <i> <name> hash= type= min= max= def= raw= vtype=`, floats as
 * IEEE-754 bits): a `# inputs <n>` line when the patch has input channels, entries 0..k-1 from hv_getParameterInfo
 * (the extern receivers) with their raw / type attributes from the IR json, then the out parameters and out events
 * from the IR json (param_meta.h, which tests/oracle/hvcc_meta.py writes beside hvcc's C), or `# no host parameters`.
 */
static int write_info(double sr, const char *path) {
  FILE *f = fopen(path, "w");
  if (!f) { fprintf(stderr, "cannot open %s\n", path); return 2; }
  HeavyContextInterface *c = hv_heavy_new_with_options(sr, 10, 11, 0);
  if (!c) { fprintf(stderr, "hvcc_render: hv_heavy_new_with_options failed\n"); return 4; }
  int nin = hv_getNumInputChannels(c);
  if (nin > 0) fprintf(f, "# inputs %d\n", nin);
  int n = hv_getParameterInfo(c, 0, NULL);
  if (n != PM_N_IN) fprintf(f, "# getParameterInfo count %d != the IR's %d extern receivers\n", n, PM_N_IN);
  int i = 0;
  for (; i < n; ++i) {
    HvParameterInfo info;
    hv_getParameterInfo(c, i, &info);
    info_line(f, i, info.name, info.hash, (int)info.type, info.minVal, info.maxVal, info.defaultVal,
              i < PM_N_IN ? PM_IN_RAW[i] : "?", i < PM_N_IN ? PM_IN_VTYPE[i] : "?");
  }
  for (int k = 0; k < PM_N_OUT; ++k, ++i)
    info_line(f, i, PM_OUT[k].name, PM_OUT[k].hash, PM_OUT[k].type, PM_OUT[k].mn, PM_OUT[k].mx, PM_OUT[k].d,
              PM_OUT[k].raw, PM_OUT[k].vt);
  if (n + PM_N_OUT == 0) fputs("# no host parameters\n", f);
  hv_heavy_free(c);
  fclose(f);
  return 0;
}
#endif

int main(int argc, char **argv) {
  if (argc > 1 && strcmp(argv[1], "--info") == 0) {
#ifdef HVCC_RENDER_INFO
    if (argc != 4) { fprintf(stderr, "usage: %s --info <out.info> <sample rate>\n", argv[0]); return 2; }
    return write_info(atof(argv[3]), argv[2]);
#else
    fprintf(stderr, "hvcc_render: built without HVCC_RENDER_INFO (no param_meta.h): no --info\n");
    return 2;
#endif
  }
  int sends = 0;
  if (argc > 1 && strcmp(argv[1], "--sends") == 0) {
    sends = 1;
    argv[1] = argv[0];
    argv++;
    argc--;
  }
  if (argc != 5 && argc != 6) {
    fprintf(stderr, "usage: %s [--sends] <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]\n", argv[0]);
    return 2;
  }
  double sr = atof(argv[3]);
  long frames = atol(argv[4]);
  int nev, next = 0;
  test_event *ev = test_events_read(argc == 6 ? argv[5] : NULL, &nev);
  FILE *out = fopen(argv[1], "wb");
  g_trace = fopen(argv[2], "w");
  if (!out || !g_trace) { fprintf(stderr, "cannot open output\n"); return 2; }
  HeavyContextInterface *c = hv_heavy_new_with_options(sr, 10, 11, 0);
  if (!c) { fprintf(stderr, "hvcc_render: hv_heavy_new_with_options failed\n"); return 4; }
  hv_setPrintHook(c, &print_hook);
  if (sends) hv_setSendHook(c, &send_hook);
  hv_uint32_t *hash = malloc(((size_t)nev + 1) * sizeof *hash);
  void *msg_buf = malloc(hv_msg_getByteSize(TEST_EVENT_MAX));
  if (!hash || !msg_buf) { fprintf(stderr, "out of memory\n"); return 2; }
  /* An event the host expects refused (tests/events.h `!<target>`) reaches no receive: nothing is sent for it. */
  for (int i = 0; i < nev; i++)
    hash[i] = ev[i].by_hash ? ev[i].hash : ev[i].refused ? 0 : receiver_hash(c, ev[i].name);
  int nin = hv_getNumInputChannels(c), nout = hv_getNumOutputChannels(c);
  int nch = nout > 2 ? nout : 2;
  float *in = calloc((size_t)(nin > 0 ? nin : 1) * TICK, sizeof(float));
  float *buf = calloc((size_t)nch * TICK, sizeof(float));
  float inter[2 * TICK];
  if (!in || !buf) { fprintf(stderr, "out of memory\n"); return 2; }
  for (long done = 0; done < frames; done += TICK) {
    for (; next < nev && ev[next].frame <= done; next++) {
      test_event *e = &ev[next];
      int one = e->kind == 3 && e->n == 1 && e->delay_ms == 0; /* a one-atom msg: hvcc's call for that atom */
      if (e->refused) {
        continue;
      } else if (one && e->type[0] == TEST_ATOM_SYMBOL) {
        hv_sendSymbolToReceiver(c, hash[next], e->sym[0]);
      } else if ((e->kind == 0 || (one && e->type[0] == TEST_ATOM_BANG)) && e->delay_ms == 0) {
        hv_sendBangToReceiver(c, hash[next]);
      } else if ((e->kind == 1 || one) && e->delay_ms == 0) {
        hv_sendFloatToReceiver(c, hash[next], e->value[0]);
      } else if (e->kind == 3) {
        /* A msg: atom i is element i, typed, sent with the event's delay (the message hv_sendMessageToReceiverV
         * builds from a format of `b` / `f` / `s` letters). */
        HvMessage *m = (HvMessage *)msg_buf;
        hv_msg_init(m, e->n, 0);
        for (int i = 0; i < e->n; i++) {
          if (e->type[i] == TEST_ATOM_BANG) hv_msg_setBang(m, i);
          else if (e->type[i] == TEST_ATOM_FLOAT) hv_msg_setFloat(m, i, e->value[i]);
          else hv_msg_setSymbol(m, i, e->sym[i]);
        }
        if (!hv_sendMessageToReceiver(c, hash[next], e->delay_ms, m)) {
          fprintf(stderr, "hvcc_render: hvcc's input queue is full at event %d (frame %ld)\n", next + 1, e->frame);
          return 3;
        }
      } else {
        /* A list, or a bang or float with a delay: the message hv_sendBangToReceiver / hv_sendFloatToReceiver
         * would build (one bang element; one float), sent with the delay. */
        HvMessage *m = (HvMessage *)msg_buf;
        hv_msg_init(m, ev[next].kind == 0 ? 1 : ev[next].n, 0);
        if (ev[next].kind == 0) hv_msg_setBang(m, 0);
        for (int i = 0; i < ev[next].n; i++) hv_msg_setFloat(m, i, ev[next].value[i]);
        if (!hv_sendMessageToReceiver(c, hash[next], ev[next].delay_ms, m)) {
          fprintf(stderr, "hvcc_render: hvcc's input queue is full at event %d (frame %ld)\n", next + 1, ev[next].frame);
          return 3;
        }
      }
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
  free(msg_buf);
  free(ev);
  return 0;
}
