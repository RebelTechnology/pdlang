/*
 * param_hv_main.c -- the hvcc side of the host-PARAMETER driver
 * (`tests/tools/param_vectors.py`). midi_hv_main.c's main for hvcc's GENERATED C, plus (quote labels:
 * crates/pdlang-codegen/testdata/hvparam/hvcc_quotes.txt):
 *
 *   - a SEND hook (hv_setSendHook; every extern send calls it synchronously, BEFORE the in-patch
 *     receivers, [G2]) printing "[@ %.3f] send <sendName>: <hv_msg_toString(msg)>", the
 *     message ts in ms as the print hook prints it;
 *   - `send <hash-hex> <delay_ms>` with NO float = a bang (hvcc's hv_sendBangToReceiver builds a
 *     1-element bang message, [H2] [H3]; here through hv_sendMessageToReceiver with the delay);
 *   - argv[1] == "info": print hvcc's parameter metadata instead of running, one line per entry in
 *     pdlang's `param_info_lines` format: entries 0..k from hv_getParameterInfo (the extern
 *     receivers, [G4]) with their raw / type attribute strings from the IR json, then the out
 *     parameters and out events from the IR json (`param_meta.h`, written by param_vectors.py next
 *     to the generated C; its float literals are the IR's Python reprs + `f`, exactly as ir2c's
 *     template writes `{{v.attributes.min}}f`). Floats as IEEE-754 bits.
 *
 *   hv_heavy_new_with_options(48000.0, 10, 11, 0); hv_setPrintHook; hv_setSendHook;
 *   event list on stdin: send <hash-hex> <delay_ms> [<f1> ...] | process <n>
 *     | in <channel 0-based> <f32 bits hex> ... (the input of a patch with adc~; see main)
 * Lines starting with '#' and blank lines are ignored. At most 16 floats. Exit 3 on a malformed line.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <alloca.h>

#include "Heavy_heavy.h"
#include "param_meta.h"

/* argv[1] == "audio" -> the hooks print nothing and every `process <n>` writes the
 * block's output to stdout as raw little-endian f32: n samples of channel 0, then n of channel 1
 * (hv_processInline's non-interleaved layout). The event list is the same. A channel hvcc does not have reads
 * as 0.0 (the buffer is cleared before every block, see main). */
static int g_audio = 0;

static void printHook(HeavyContextInterface *c, const char *name, const char *s, const HvMessage *m) {
  if (g_audio) return;
  printf("[@ %.3f] %s: %s\n", hv_samplesToMilliseconds(c, hv_msg_getTimestamp(m)), name, s);
}

static void sendHook(HeavyContextInterface *c, const char *name, hv_uint32_t hash, const HvMessage *m) {
  (void) hash;
  if (g_audio) return;
  char *s = hv_msg_toString(m);
  printf("[@ %.3f] send %s: %s\n", hv_samplesToMilliseconds(c, hv_msg_getTimestamp(m)), name, s);
  free(s);
}

static uint32_t bits(float f) {
  uint32_t u;
  memcpy(&u, &f, sizeof u);
  return u;
}

static void line(int i, const char *name, uint32_t hash, int type, float mn, float mx, float d,
                 const char *raw, const char *vt) {
  printf("param %d %s hash=0x%08X type=%d min=0x%08X max=0x%08X def=0x%08X raw=%s vtype=%s\n", i, name,
         (unsigned) hash, type, (unsigned) bits(mn), (unsigned) bits(mx), (unsigned) bits(d), raw, vt);
}

int main(int argc, char **argv) {
  HeavyContextInterface *c = hv_heavy_new_with_options(48000.0, 10, 11, 0);
  /* hvcc's input channel count (getNumInputChannels = numInputBuffers). */
  const int nin = hv_getNumInputChannels(c);
  if (argc > 1 && !strcmp(argv[1], "info")) {
    if (nin > 0) printf("# inputs %d\n", nin);
    const int n = hv_getParameterInfo(c, 0, NULL);
    if (n != PM_N_IN) {
      printf("# getParameterInfo count %d != the IR's %d extern receivers\n", n, PM_N_IN);
    }
    int i = 0;
    for (; i < n; ++i) {
      HvParameterInfo info;
      hv_getParameterInfo(c, i, &info);
      line(i, info.name, info.hash, (int) info.type, info.minVal, info.maxVal, info.defaultVal,
           i < PM_N_IN ? PM_IN_RAW[i] : "?", i < PM_N_IN ? PM_IN_VTYPE[i] : "?");
    }
    for (int k = 0; k < PM_N_OUT; ++k, ++i) {
      line(i, PM_OUT[k].name, PM_OUT[k].hash, PM_OUT[k].type, PM_OUT[k].mn, PM_OUT[k].mx, PM_OUT[k].d,
           PM_OUT[k].raw, PM_OUT[k].vt);
    }
    if (n + PM_N_OUT == 0) printf("# no host parameters\n");
    hv_delete(c);
    return 0;
  }
  hv_setPrintHook(c, &printHook);
  hv_setSendHook(c, &sendHook);
  if (argc > 1 && !strcmp(argv[1], "audio")) g_audio = 1;
  /* hvcc's hv_processInline writes only the channels the patch has (getNumOutputChannels =
   * the dac~ channel count; none for a patch without dac~, one for a `dac~ 1`), at offset c * n of the NON-interleaved block.
   * A channel hvcc does not write (the whole 2n of a patch without dac~, the second channel of a one-channel dac~) would
   * otherwise hold the previous block's samples, so every `process <n>` clears max(2, nout) channels of n floats before
   * the call: the audio the harness compares is hvcc's output and zeros where hvcc has no channel. The buffer holds
   * max(2, nout) channels of up to 16384 samples. */
  const int nout = hv_getNumOutputChannels(c);
  const int nch = nout > 2 ? nout : 2;
  float *out = (float *) calloc((size_t) nch * 16 * 1024, sizeof(float));
  if (!out) return 4;
  /* The input of a patch with adc~ (nin > 0): `in <c> <hex8> ...` lines append f32 samples (IEEE-754 bits
   * as hex, the shared input file's bytes) to channel c's staging buffer; `process <n>` hands hvcc a NON-interleaved
   * buffer of nin channels x n (hv_processInline's layout, hvcc's ir2c/static/HvHeavy.h): channel c = its first n
   * staged samples, ZERO where fewer were staged (a channel the input file lacks); the staging is then emptied.
   * nin == 0 (every patch without adc~): no `in` line is sent and hvcc gets NULL. */
  float *in = nin > 0 ? (float *) calloc((size_t) nin * 16 * 1024, sizeof(float)) : NULL;
  float *stage = nin > 0 ? (float *) calloc((size_t) nin * 16 * 1024, sizeof(float)) : NULL;
  int *staged = nin > 0 ? (int *) calloc((size_t) nin, sizeof(int)) : NULL;
  char buf[1024];
  while (fgets(buf, sizeof buf, stdin)) {
    char *tok = strtok(buf, " \t\r\n");
    if (!tok || tok[0] == '#') continue;
    if (!strcmp(tok, "process")) {
      char *a = strtok(NULL, " \t\r\n");
      int n = a ? atoi(a) : 0;
      if (n < 1 || n > 16 * 1024) return 3;
      if (in) {
        for (int ch = 0; ch < nin; ++ch) {
          for (int j = 0; j < n; ++j) in[ch * n + j] = j < staged[ch] ? stage[ch * 16 * 1024 + j] : 0.0f;
          staged[ch] = 0;
        }
      }
      memset(out, 0, (size_t) nch * (size_t) n * sizeof(float));
      hv_processInline(c, in, out, n);
      if (g_audio) fwrite(out, sizeof(float), (size_t) (2 * n), stdout);
    } else if (!strcmp(tok, "in")) {
      char *a = strtok(NULL, " \t\r\n");
      if (!a) return 3;
      const int ch = atoi(a);
      char *h;
      while ((h = strtok(NULL, " \t\r\n"))) {
        if (ch < 0 || ch >= nin) continue; /* a channel hvcc does not have: dropped */
        if (staged[ch] >= 16 * 1024) return 3;
        uint32_t u = (uint32_t) strtoul(h, NULL, 16);
        memcpy(&stage[ch * 16 * 1024 + staged[ch]], &u, sizeof u);
        staged[ch]++;
      }
    } else if (!strcmp(tok, "send")) {
      char *h = strtok(NULL, " \t\r\n");
      char *d = strtok(NULL, " \t\r\n");
      if (!h || !d) return 3;
      hv_uint32_t hash = (hv_uint32_t) strtoul(h, NULL, 16);
      double delay = atof(d);
      float f[16];
      int n = 0;
      char *a;
      while ((a = strtok(NULL, " \t\r\n")) && n < 16) f[n++] = (float) atof(a);
      HvMessage *m = (HvMessage *) alloca(hv_msg_getByteSize((hv_uint32_t) (n ? n : 1)));
      if (n == 0) {
        hv_msg_init(m, 1, 0);
        hv_msg_setBang(m, 0);
      } else {
        hv_msg_init(m, n, 0);
        for (int i = 0; i < n; ++i) hv_msg_setFloat(m, i, f[i]);
      }
      hv_sendMessageToReceiver(c, hash, delay, m);
    } else {
      return 3;
    }
  }
  fflush(stdout);
  hv_delete(c);
  free(out);
  free(in);
  free(stage);
  free(staged);
  return 0;
}
