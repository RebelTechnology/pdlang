/*
 * pdlang host-PARAMETER shim -- the pdlang side of the parameter driver
 * (`tests/tools/param_vectors.py`). NON-DSP glue only: the patch is pdlang's emitted LLVM IR (ctx ABI,
 * `pdlang render-emit-ctx[-wasm|-arm]`); this file feeds the event list on STDIN through the ctx
 * ABI exactly as tests/tools/param_hv_main.c feeds hvcc's build:
 *
 *   send <hash-hex> <delay_ms> [<f1> ...]  -> pdlang_send(ctx, index, delay_ms, f as float atoms, n)
 *                                             (n = 0: a bang, docs/STATE-ABI.md "Host message input"), the
 *                                             index that of the input entry of pdlang_param_info whose name
 *                                             has that hvcc hash; a hash no entry has is dropped, as hvcc
 *                                             drops it
 *   process <n>                            -> pdlang_process(ctx, out, n)
 *
 * The print hook prints pdlang_print_shim.c's text (hvcc's printHook, op for op). The host output
 * hook `pdlang_host_send` prints what param_hv_main.c's send hook prints: "[@ %.3f] send <name>:
 * <floats %g | bang>", the NAME that of the module's own descriptor entry (`pdlang_param_info`) the
 * call's index names. argv[1] == "info": print the descriptor (pdlang's `param_info_lines` format) and exit.
 * One source for native (gcc), wasm32-wasip1 (wasi-sdk, under wasmtime) and thumbv7em (link only).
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

typedef struct {
  const char *name;
  int32_t type; /* hvcc's HvParameterType */
  float min, max, def;
  const char *raw;
  const char *vtype;
} pdlang_param_info_t;

/* Every module defines every entry point (docs/STATE-ABI.md "Entry points"): a module without an adc~ has
 * pdlang_num_inputs() == 0 and is run through pdlang_process; one without a host receiver refuses every
 * pdlang_send; one without any extern (a plain control / signal probe row, e.g. r57_03) has a descriptor of 0
 * entries, exactly what hvcc's info prints for it ("# no host parameters"). */
extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
extern void pdlang_process(void *ctx, float *const *out, int32_t n);
extern void pdlang_process_in(void *ctx, const float *const *in, float *const *out, int32_t n);
extern int32_t pdlang_num_inputs(void);
extern int32_t pdlang_send(void *ctx, int32_t receiver, double delay_ms, const pdlang_atom *atoms, int32_t n);
extern int32_t pdlang_param_info(int32_t index, pdlang_param_info_t *info);

static int32_t param_info(int32_t index, pdlang_param_info_t *info) { return pdlang_param_info(index, info); }

/* hvcc's name hash (HvUtils.c hv_string_to_hash; crates/pdlang-control/src/control/prims.rs hv_hash_str), which the
 * event list addresses a receiver by and the info line prints. The descriptor does not carry it. */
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
    const int32_t k = param_info(0, NULL);
    g_hash = malloc(((size_t)k + 1) * sizeof *g_hash);
    if (!g_hash) exit(2);
    for (int32_t j = 0; j < k; ++j) {
      pdlang_param_info_t info;
      param_info(j, &info);
      g_hash[j] = hv_hash(info.name);
    }
  }
  return g_hash[i];
}

/* The index of the input entry (type 0, 2 or 4) whose name has hvcc's hash `hash`, or -1 for none. */
static int32_t input_index(uint32_t hash) {
  const int32_t k = param_info(0, NULL);
  for (int32_t i = 0; i < k; ++i) {
    pdlang_param_info_t info;
    param_info(i, &info);
    if (entry_hash(i) == hash && (info.type == 0 || info.type == 2 || info.type == 4)) return i;
  }
  return -1;
}

static double g_sr = 48000.0;
/* argv[1] == "audio" -> the hooks print nothing and every `process <n>` writes the
 * block's output to stdout as raw f32 (n samples of L, then n of R: pdlang_process's layout), exactly as
 * param_hv_main.c's audio mode does for hvcc. `audio <sr>` also sets g_sr (pdref.render_pdlang_ctx);
 * `audio` alone stays at 48000. */
static int g_audio = 0;

static void fmt_atoms(char *buf, size_t cap, const pdlang_atom *atoms, int32_t n) {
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
    if (pos + l + 2 >= cap) break;
    if (i > 0) buf[pos++] = ' ';
    memcpy(buf + pos, tok, l + 1);
    pos += l;
  }
}

void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples,
                       const pdlang_atom *atoms, int32_t n) {
  (void)ctx;
  if (g_audio) return;
  char buf[4096];
  fmt_atoms(buf, sizeof buf, atoms, n);
  const float ms = (float)(1000.0 * (double)ts_samples / g_sr);
  printf("[@ %.3f] %s: %s\n", ms, label, buf);
}

/* `print~`'s block (docs/STATE-ABI.md): `s` holds its nine lines, each ended by a newline; each is printed as
 * `[@ <ms>] <line>`, the form of a control print's line, so the harness reads both alike. */
void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s) {
  (void)ctx;
  if (g_audio) return;
  const float ms = (float)(1000.0 * (double)ts_samples / g_sr);
  while (*s) {
    const char *e = strchr(s, '\n');
    const size_t len = e ? (size_t)(e - s) : strlen(s);
    printf("[@ %.3f] %.*s\n", ms, (int)len, s);
    if (!e) break;
    s = e + 1;
  }
}

/* `send` is the index of the send's descriptor entry (type 1, 3 or 5): its name is the one hvcc's hook gets. */
void pdlang_host_send(void *ctx, int32_t send, uint32_t ts_samples, const pdlang_atom *a, int32_t n) {
  (void)ctx;
  if (g_audio) return;
  const char *name = "?";
  pdlang_param_info_t info;
  if (send >= 0 && send < param_info(0, NULL)) {
    param_info(send, &info);
    name = info.name;
  }
  char buf[4096];
  if (n == 0) {
    snprintf(buf, sizeof buf, "%s", "bang");
  } else {
    fmt_atoms(buf, sizeof buf, a, n < 16 ? n : 16);
  }
  const float ms = (float)(1000.0 * (double)ts_samples / g_sr);
  printf("[@ %.3f] send %s: %s\n", ms, name, buf);
}

static uint32_t bits(float x) {
  uint32_t u;
  memcpy(&u, &x, sizeof u);
  return u;
}

int main(int argc, char **argv) {
  const int nin = (int)pdlang_num_inputs();
  if (argc > 1 && !strcmp(argv[1], "info")) {
    if (nin > 0) printf("# inputs %d\n", nin);
    const int32_t k = param_info(0, NULL);
    for (int32_t i = 0; i < k; ++i) {
      pdlang_param_info_t p;
      if (param_info(i, &p) != k) return 5;
      printf("param %d %s hash=0x%08X type=%d min=0x%08X max=0x%08X def=0x%08X raw=%s vtype=%s\n", (int)i,
             p.name, (unsigned)entry_hash(i), (int)p.type, (unsigned)bits(p.min), (unsigned)bits(p.max),
             (unsigned)bits(p.def), p.raw, p.vtype);
    }
    if (k == 0) printf("# no host parameters\n");
    return 0;
  }
  if (argc > 1 && !strcmp(argv[1], "audio")) {
    g_audio = 1;
    /* `audio <sr>` renders at <sr>; `audio` alone keeps 48000 (param_vectors.py). */
    if (argc > 2) g_sr = atof(argv[2]);
  } else if (argc > 1) {
    g_sr = atof(argv[1]);
  }
  const size_t sz = (size_t)pdlang_ctx_size();
  void *ctx = aligned_alloc(16, sz ? (sz + 15) / 16 * 16 : 16);
  /* The output block is cleared before every `process <n>` (param_hv_main.c does the same for hvcc), so what the
   * harness reads is what the module wrote and 0.0 where it wrote nothing (the buffer is malloc'd once and reused
   * across blocks of different sizes). Built with -DPDLANG_SHIM_POISON_OUT the block is filled with a quiet NaN instead
   * (a CHECK, never used by a gate): every sample the module does not write then shows up as NaN, which proves the module itself
   * writes both channels of every block. */
  float *out = (float *)malloc(2 * 16 * 1024 * sizeof(float));
  /* The same `in` lines and the same NON-interleaved nin x n input block as param_hv_main.c (zero where
   * fewer samples were staged), handed to pdlang_process_in. */
  float *in = nin > 0 ? (float *)calloc((size_t)nin * 16 * 1024, sizeof(float)) : NULL;
  float *stage = nin > 0 ? (float *)calloc((size_t)nin * 16 * 1024, sizeof(float)) : NULL;
  int *staged = nin > 0 ? (int *)calloc((size_t)nin, sizeof(int)) : NULL;
  /* in[c]: input channel c's n floats, each block's channel c of `in` */
  const float **in_ch = nin > 0 ? (const float **)calloc((size_t)nin, sizeof(float *)) : NULL;
  if (!ctx || !out || (nin > 0 && (!in || !stage || !staged || !in_ch))) return 4;
  if (nin == 0 && !pdlang_process) return 6;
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
#ifdef PDLANG_SHIM_POISON_OUT
      for (int j = 0; j < 2 * n; ++j) out[j] = __builtin_nanf("");
#else
      memset(out, 0, (size_t)(2 * n) * sizeof(float));
#endif
      float *const out_ch[2] = {out, out + n}; /* [n L][n R], the layout `audio` writes */
      if (nin > 0) {
        for (int ch = 0; ch < nin; ++ch) {
          for (int j = 0; j < n; ++j) in[ch * n + j] = j < staged[ch] ? stage[ch * 16 * 1024 + j] : 0.0f;
          staged[ch] = 0;
        }
        for (int ch = 0; ch < nin; ++ch) in_ch[ch] = in + (size_t)ch * n;
        pdlang_process_in(ctx, in_ch, out_ch, n);
      } else {
        pdlang_process(ctx, out_ch, n);
      }
      if (g_audio) fwrite(out, sizeof(float), (size_t)(2 * n), stdout);
    } else if (!strcmp(tok, "in")) {
      char *a = strtok(NULL, " \t\r\n");
      if (!a) return 3;
      const int ch = atoi(a);
      char *h;
      while ((h = strtok(NULL, " \t\r\n"))) {
        if (ch < 0 || ch >= nin) continue; /* a channel the module does not have: dropped */
        if (staged[ch] >= 16 * 1024) return 3;
        uint32_t u = (uint32_t)strtoul(h, NULL, 16);
        memcpy(&stage[ch * 16 * 1024 + staged[ch]], &u, sizeof u);
        staged[ch]++;
      }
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
        f[n].f = (float)atof(a);
        f[n++].s = NULL;
      }
      const int32_t idx = input_index(hash);
      if (idx >= 0) (void)pdlang_send(ctx, idx, delay, f, n);
    } else {
      return 3;
    }
  }
  fflush(stdout);
  free(out);
  free(ctx);
  free(in);
  free(stage);
  free(staged);
  return 0;
}
