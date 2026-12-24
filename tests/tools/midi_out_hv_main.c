/*
 * midi_out_hv_main.c -- the hvcc side of the MIDI OUTPUT driver
 * (`tests/tools/midi_vectors.py --midi-out`). midi_hv_main.c + hvcc's tests/src/test_midi_out.cpp
 * send hook: the event list read from STDIN goes to hvcc's own host-input API exactly as
 * midi_hv_main.c feeds it (test_midi_out.cpp's main is test_midi.cpp's except for the hook it sets,
 * crates/pdlang-codegen/testdata/midiout/hvcc_gen_C.txt), and every extern send (`s __hv_<x>out @hv_param`)
 * reaches `sendHook`, copied VERBATIM below from test_midi_out.cpp:38-45 (the out hashes) and :66-117
 * (the hook; crates/pdlang-codegen/testdata/midiout/hvcc_quotes.txt [D3] [D4]).
 *
 * ONE deviation from test_midi_out.cpp: the print hook of test_midi.cpp is ALSO set, so a probe that
 * prints shows its print lines interleaved with the hook's (both hooks are called synchronously from
 * the dispatch, quotes [G1] [G3]). hvcc's own test sets no print hook; a vector without a `print`
 * (all 14 upstream ones) prints exactly what test_midi_out.cpp prints.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <alloca.h>

#include "Heavy_heavy.h"

/* ---- VERBATIM tests/src/test_midi_out.cpp:38-45 ---- */
#define HV_HASH_NOTEOUT         0xD1D4AC2
#define HV_HASH_CTLOUT          0xE5e2A040
#define HV_HASH_POLYTOUCHOUT    0xD5ACA9D1
#define HV_HASH_PGMOUT          0x8753E39E
#define HV_HASH_TOUCHOUT        0x476D4387
#define HV_HASH_BENDOUT         0xE8458013
#define HV_HASH_MIDIOUT         0x6511DE55
#define HV_HASH_MIDIOUTPORT     0x165707E4

/* ---- VERBATIM tests/src/test_midi_out.cpp:66-117 ---- */
void sendHook(HeavyContextInterface *c, const char *sendName, hv_uint32_t sendHash, const HvMessage *msg) {
  double timestamp = hv_samplesToMilliseconds(c, hv_msg_getTimestamp(msg));

  switch (sendHash) {
    case HV_HASH_NOTEOUT: {
      float note = hv_msg_getFloat(msg, 0);
      float velocity = hv_msg_getFloat(msg, 1);
      float channel = hv_msg_getFloat(msg, 2);
      printf("[@ %.3f] noteout: %.0f %.0f %.0f\n", timestamp, note, velocity, channel);
      break;
    }
    case HV_HASH_CTLOUT: {
      float value = hv_msg_getFloat(msg, 0);
      float cc = hv_msg_getFloat(msg, 1);
      float channel = hv_msg_getFloat(msg, 2);
      printf("[@ %.3f] ctlout: %.0f %.0f %.0f\n", timestamp, value, cc, channel);
      break;
    }
    case HV_HASH_POLYTOUCHOUT: {
      float value = hv_msg_getFloat(msg, 0);
      float note = hv_msg_getFloat(msg, 1);
      float channel = hv_msg_getFloat(msg, 2);
      printf("[@ %.3f] polytouchout: %.0f %.0f %.0f\n", timestamp, value, note, channel);
      break;
    }
    case HV_HASH_PGMOUT: {
      float pgm = hv_msg_getFloat(msg, 0);
      float channel = hv_msg_getFloat(msg, 1);
      printf("[@ %.3f] pgmout: %.0f %.0f\n", timestamp, pgm, channel);
      break;
    }
    case HV_HASH_TOUCHOUT: {
      float value = hv_msg_getFloat(msg, 0);
      float channel = hv_msg_getFloat(msg, 1);
      printf("[@ %.3f] touchout: %.0f %.0f\n", timestamp, value, channel);
      break;
    }
    case HV_HASH_BENDOUT: {
      float value = hv_msg_getFloat(msg, 0);
      float channel = hv_msg_getFloat(msg, 1);
      printf("[@ %.3f] bendout: %.0f %.0f\n", timestamp, value, channel);
      break;
    }
    case HV_HASH_MIDIOUT: {
      float byte = hv_msg_getFloat(msg, 0);
      printf("[@ %.3f] midiout: %.0f\n", timestamp, byte);
      break;
    }
    default:
      break;
  }
}
/* ---- end of verbatim ---- */

static void printHook(HeavyContextInterface *c, const char *name, const char *s, const HvMessage *m) {
  printf("[@ %.3f] %s: %s\n", hv_samplesToMilliseconds(c, hv_msg_getTimestamp(m)), name, s);
}

int main(void) {
  HeavyContextInterface *c = hv_heavy_new_with_options(48000.0, 10, 11, 0);
  hv_setPrintHook(c, &printHook);
  hv_setSendHook(c, &sendHook);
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
