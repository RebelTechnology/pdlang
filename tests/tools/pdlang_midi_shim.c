/*
 * pdlang MIDI host-input shim -- the pdlang side of the MIDI driver
 * (`tests/tools/midi_vectors.py`). NON-DSP glue only: the patch is pdlang's emitted LLVM IR
 * (ctx ABI, `pdlang render-emit-ctx[-wasm|-arm]`); this file reads an event list from STDIN
 * and feeds it through the ctx ABI's host message-input entry point (docs/STATE-ABI.md,
 * "Host message input"), exactly as tests/tools/midi_hv_main.c feeds hvcc's build:
 *
 *   send <hash-hex> <delay_ms> <f1> [<f2> ...]  -> pdlang_send(ctx, index, delay_ms, f as float atoms, n),
 *                                                  the index that of the input entry of pdlang_param_info
 *                                                  with that hash (a MIDI input receiver's "receive in" entry)
 *   process <n>                                 -> pdlang_process(ctx, out, n)
 *
 * `?` = a value hvcc's own test main leaves undefined; 0.0f here too. The print hook is
 * pdlang_print_shim.c's (hvcc's printHook text, op for op). One source for native (gcc),
 * wasm32-wasip1 (wasi-sdk, under wasmtime, stdin) and thumbv7em (link only).
 * Usage: <exe> [sampleRate] < events.txt
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
  uint32_t type; /* 0 bang, 1 float, 2 symbol */
  float f;
  const char *s;
} pdlang_atom;

extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
extern void pdlang_process(void *ctx, float *const *out, int32_t n);
typedef struct {
  const char *name;
  int32_t type; /* hvcc's HvParameterType; 4 a "receive in" entry, 5 a "send out" entry */
  float min, max, def;
  const char *raw;
  const char *vtype;
} pdlang_param_info_t;

/* Every module defines both (docs/STATE-ABI.md "Entry points"): a module with only MIDI OUTPUT objects has no host
 * receiver, so its `pdlang_send` refuses every call (its descriptor holds only its "send out" entries), and a module
 * with neither has a descriptor of 0 entries. A send to a hash no input entry has (such a module's, or a receiver
 * the patch does not bind) is dropped here, as hvcc drops a message to a hash it has no receiver for. */
extern int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);
extern int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);

/* hvcc's name hash (HvUtils.c hv_string_to_hash; crates/pdlang-control/src/control/prims.rs hv_hash_str), which the
 * event list addresses a receiver by. The descriptor does not carry it. */
static uint32_t hv_hash(const char *str) {
  const uint32_t m = 0x5bd1e995;
  size_t len = strlen(str);
  uint32_t x = (uint32_t)len;
  const unsigned char *s = (const unsigned char *)str;
  while (len >= 4) {
    uint32_t k = (uint32_t)s[0] | (uint32_t)s[1] << 8 | (uint32_t)s[2] << 16 | (uint32_t)s[3] << 24;
    k *= m;
    k ^= k >> 24;
    k *= m;
    x *= m;
    x ^= k;
    s += 4;
    len -= 4;
  }
  switch (len) {
    case 3: x ^= (uint32_t)s[2] << 16; /* fall through */
    case 2: x ^= (uint32_t)s[1] << 8;  /* fall through */
    case 1: x ^= (uint32_t)s[0]; x *= m;
  }
  x ^= x >> 13;
  x *= m;
  x ^= x >> 15;
  return x;
}

/* hvcc's hash of each descriptor entry's name, by index, computed once (entry_hash). */
static uint32_t *g_hash;

/* hvcc's hash of the name of descriptor entry i (0 <= i < the entry count). */
static uint32_t entry_hash(int32_t i) {
  if (!g_hash) {
    const int32_t k = pdlang_param_info(0, NULL);
    g_hash = malloc(((size_t)k + 1) * sizeof *g_hash);
    if (!g_hash) exit(2);
    for (int32_t j = 0; j < k; ++j) {
      pdlang_param_info_t info;
      pdlang_param_info(j, &info);
      g_hash[j] = hv_hash(info.name);
    }
  }
  return g_hash[i];
}

/* The index of the input entry (type 0, 2 or 4) whose name has hvcc's hash `hash`, or -1 for none. */
static int32_t input_index(uint32_t hash) {
  const int32_t k = pdlang_param_info(0, NULL);
  for (int32_t i = 0; i < k; ++i) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    if (entry_hash(i) == hash && (info.type == 0 || info.type == 2 || info.type == 4)) return i;
  }
  return -1;
}

static double g_sr = 48000.0;

void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples,
                       const pdlang_atom *atoms, int32_t n) {
  (void)ctx;
  char buf[4096];
  size_t pos = 0;
  buf[0] = '\0';
  for (int32_t i = 0; i < n; ++i) {
    char tok[256];
    switch (atoms[i].type) {
      case 0: snprintf(tok, sizeof tok, "%s", "bang"); break;
      case 1: snprintf(tok, sizeof tok, "%g", (double)atoms[i].f); break;
      case 2: snprintf(tok, sizeof tok, "%s", atoms[i].s ? atoms[i].s : "(null)"); break;
      default: snprintf(tok, sizeof tok, "?%u", (unsigned)atoms[i].type); break;
    }
    size_t l = strlen(tok);
    if (pos + l + 2 >= sizeof buf) break;
    if (i > 0) buf[pos++] = ' ';
    memcpy(buf + pos, tok, l + 1);
    pos += l;
  }
  const float ms = (float)(1000.0 * (double)ts_samples / g_sr);
  printf("[@ %.3f] %s: %s\n", ms, label, buf);
}

/* The text hook of a module with a `print~` (docs/STATE-ABI.md): `s` holds the block's nine lines, each ended by a
 * newline; each is printed as `[@ <ms>] <line>`, as a control print's line. */
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s) {
  (void)ctx;
  const float ms = (float)(1000.0 * (double)ts_samples / g_sr);
  while (*s) {
    const char *e = strchr(s, '\n');
    const size_t len = e ? (size_t)(e - s) : strlen(s);
    printf("[@ %.3f] %.*s\n", ms, (int)len, s);
    if (!e) break;
    s = e + 1;
  }
}

/* The host OUTPUT hook (docs/STATE-ABI.md "Host output").
 * A module whose patch sends to one of hvcc's MIDI output names imports it; this definition prints
 * exactly what hvcc's tests/src/test_midi_out.cpp sendHook prints for the same send (quotes [D3]
 * [D4]): the ms of the message's timestamp ("%.3f" of hv_samplesToMilliseconds' float) and the
 * floats the hook reads at its fixed indices ("%.0f"). The module only calls it with exactly the
 * float count the libs/pd abstraction sends (3 for noteout / ctlout / polytouchout, 2 otherwise).
 * `send` is the index of the send's pdlang_param_info entry (a "send out" entry, type 5), whose name
 * selects the line as hvcc's hook selects on the hash of that name; each atom is a float.
 * Any other name prints nothing (the hook's `default: break;`). A module without such a send never
 * references this symbol (the midi-input rows link without it). */
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *f, int32_t n) {
  (void)ctx;
  const double timestamp = (double)(float)(1000.0 * (double)ts_samples / g_sr);
  float a[3] = {0.0f, 0.0f, 0.0f};
  for (int32_t i = 0; i < n && i < 3; ++i) a[i] = f[i].f;
  pdlang_param_info_t info;
  if (send < 0 || send >= pdlang_param_info(0, NULL)) return;
  pdlang_param_info(send, &info);
  const char *nm = info.name;
  if (!strcmp(nm, "__hv_noteout")) printf("[@ %.3f] noteout: %.0f %.0f %.0f\n", timestamp, a[0], a[1], a[2]);
  else if (!strcmp(nm, "__hv_ctlout")) printf("[@ %.3f] ctlout: %.0f %.0f %.0f\n", timestamp, a[0], a[1], a[2]);
  else if (!strcmp(nm, "__hv_polytouchout"))
    printf("[@ %.3f] polytouchout: %.0f %.0f %.0f\n", timestamp, a[0], a[1], a[2]);
  else if (!strcmp(nm, "__hv_pgmout")) printf("[@ %.3f] pgmout: %.0f %.0f\n", timestamp, a[0], a[1]);
  else if (!strcmp(nm, "__hv_touchout")) printf("[@ %.3f] touchout: %.0f %.0f\n", timestamp, a[0], a[1]);
  else if (!strcmp(nm, "__hv_bendout")) printf("[@ %.3f] bendout: %.0f %.0f\n", timestamp, a[0], a[1]);
  else if (!strcmp(nm, "__hv_midiout")) printf("[@ %.3f] midiout: %.0f\n", timestamp, a[0]);
}

int main(int argc, char **argv) {
  if (argc > 1) g_sr = atof(argv[1]);
  const size_t sz = (size_t)pdlang_ctx_size();
  void *ctx = aligned_alloc(16, sz ? sz : 16);
  float *out = (float *)malloc(2 * 16 * 1024 * sizeof(float));
  if (!ctx || !out) return 4;
  memset(ctx, 0xA5, sz); /* garbage: pdlang_init must initialise every cell */
  pdlang_init(ctx, g_sr);
  char line[1024];
  while (fgets(line, sizeof line, stdin)) {
    char *tok = strtok(line, " \t\r\n");
    if (!tok || tok[0] == '#') continue;
    if (!strcmp(tok, "process")) {
      char *a = strtok(NULL, " \t\r\n");
      int n = a ? atoi(a) : 0;
      if (n < 1 || n > 16 * 1024) return 3;
      float *const ch[2] = {out, out + n};
      pdlang_process(ctx, ch, n);
    } else if (!strcmp(tok, "send")) {
      char *h = strtok(NULL, " \t\r\n");
      char *d = strtok(NULL, " \t\r\n");
      if (!h || !d) return 3;
      uint32_t hash = (uint32_t)strtoul(h, NULL, 16);
      double delay = atof(d);
      pdlang_atom f[16];
      int32_t n = 0;
      char *a;
      while ((a = strtok(NULL, " \t\r\n")) && n < 16) {
        f[n].type = 1;
        f[n].f = !strcmp(a, "?") ? 0.0f : (float)atof(a);
        f[n++].s = NULL;
      }
      if (n < 1) return 3;
      const int32_t idx = input_index(hash);
      if (idx >= 0) (void)pdlang_send(ctx, idx, delay, f, n);
    } else {
      return 3;
    }
  }
  fflush(stdout);
  free(out);
  free(ctx);
  return 0;
}
