/*
 * midi_hv_main.c -- the hvcc side of the MIDI host-input driver
 * (`tests/tools/midi_vectors.py`). A main for hvcc's GENERATED C that feeds an event list
 * read from STDIN to hvcc's own host-input API, the way hvcc's tests/src/test_midi.cpp
 * feeds its .mid file (crates/pdlang-codegen/testdata/midiin/hvcc_quotes.txt [D5]):
 *
 *   hv_heavy_new_with_options(48000.0, 10, 11, 0); hv_setPrintHook(printHook);
 *   for each line of the event list, in order:
 *     send <hash-hex> <delay_ms> <f1> [<f2> ...]   -> hv_sendMessageToReceiver(c, hash,
 *                                                     delay_ms, m) with m = the floats
 *                                                     (HeavyContext::sendMessageToReceiver:
 *                                                     ts = blockStart + delay samples, [Q1])
 *     process <n>                                  -> hv_processInline(c, NULL, out, n)
 *   printHook prints "[@ %.3f] %s: %s" with hv_samplesToMilliseconds(ts) (test_midi.cpp:66-68).
 *
 * `?` as a float = a value hvcc's own main leaves undefined (the 2nd float of its one-vararg
 * MIDIREALTIMEIN "ff" send); this main sends 0.0f there (stated in the event-list header).
 * Lines starting with '#' and blank lines are ignored. At most 16 floats per message.
 * Exit 3 on a malformed line.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <alloca.h>

#include "Heavy_heavy.h"

static void printHook(HeavyContextInterface *c, const char *name, const char *s, const HvMessage *m) {
  printf("[@ %.3f] %s: %s\n", hv_samplesToMilliseconds(c, hv_msg_getTimestamp(m)), name, s);
}

int main(void) {
  HeavyContextInterface *c = hv_heavy_new_with_options(48000.0, 10, 11, 0);
  hv_setPrintHook(c, &printHook);
  float *out = (float *) malloc(2 * 1024 * 16 * sizeof(float));
  char line[1024];
  while (fgets(line, sizeof line, stdin)) {
    char *tok = strtok(line, " \t\r\n");
    if (!tok || tok[0] == '#') continue;
    if (!strcmp(tok, "process")) {
      char *a = strtok(NULL, " \t\r\n");
      int n = a ? atoi(a) : 0;
      if (n < 1 || n > 16 * 1024) return 3;
      hv_processInline(c, NULL, out, n);
    } else if (!strcmp(tok, "send")) {
      char *h = strtok(NULL, " \t\r\n");
      char *d = strtok(NULL, " \t\r\n");
      if (!h || !d) return 3;
      hv_uint32_t hash = (hv_uint32_t) strtoul(h, NULL, 16);
      double delay = atof(d);
      float f[16];
      int n = 0;
      char *a;
      while ((a = strtok(NULL, " \t\r\n")) && n < 16) f[n++] = !strcmp(a, "?") ? 0.0f : (float) atof(a);
      if (n < 1) return 3;
      HvMessage *m = (HvMessage *) alloca(hv_msg_getByteSize((hv_uint32_t) n));
      hv_msg_init(m, n, 0);
      for (int i = 0; i < n; ++i) hv_msg_setFloat(m, i, f[i]);
      hv_sendMessageToReceiver(c, hash, delay, m);
    } else {
      return 3;
    }
  }
  fflush(stdout);
  hv_delete(c);
  free(out);
  return 0;
}
