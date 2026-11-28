/*
 * A decoder test of pdlang_soundfile.c's chunk walk: a WAVE or AIFF chunk whose 32-bit size runs past the end of
 * the file (up to 0xffffffff) fails the read with Pd's "unknown header format" and reads nothing, also where size_t
 * is 32 bits (wasm32, Cortex-M), where the next chunk's offset at + 8 + size would wrap below at.
 *
 *   cc -I include -o sf_chunk_test examples/host-c/sf_chunk_test.c examples/host-c/pdlang_soundfile.c && ./sf_chunk_test
 *
 * Exit 0 when every case passes; else a line per failing case and exit 1. build.sh runs it natively and on wasm32.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "pdlang.h"

int32_t pdlang_sf_decode(const uint8_t *bytes, size_t n, const char *open_error, const char *name, uint32_t skip,
                         uint32_t max_frames, int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result,
                         float *(*alloc)(void *, uint32_t), void (*post)(void *, const char *), void *user);

/* The decoder's file reader is not linked here: pdlang_host_load's print hook. */
void pdlang_host_print_str(void *ctx, uint32_t ts, const char *s) {
  (void)ctx;
  (void)ts;
  (void)s;
}

static float *no_alloc(void *u, uint32_t n) {
  (void)u;
  (void)n;
  return NULL;
}

static char last[256];
static void keep(void *u, const char *line) {
  (void)u;
  snprintf(last, sizeof last, "%s", line);
}

static void put32(uint8_t *p, uint32_t v, int big) {
  for (int i = 0; i < 4; ++i) p[i] = (uint8_t)(big ? v >> (24 - 8 * i) : v >> (8 * i));
}

/* A WAVE file: RIFF header, a 16-byte mono 16-bit fmt chunk, a "junk" chunk of size `size` holding 4 bytes, and a
 * data chunk of 4 bytes after it. 52 bytes. */
static size_t wave(uint8_t *b, uint32_t size) {
  memset(b, 0, 64);
  memcpy(b, "RIFF", 4);
  put32(b + 4, 44, 0);
  memcpy(b + 8, "WAVE", 4);
  memcpy(b + 12, "fmt ", 4);
  put32(b + 16, 16, 0);
  b[20] = 1;               /* PCM */
  b[22] = 1;               /* mono */
  put32(b + 24, 44100, 0); /* rate */
  put32(b + 28, 88200, 0);
  b[32] = 2;
  b[34] = 16;              /* bits */
  memcpy(b + 36, "junk", 4);
  put32(b + 40, size, 0);
  memcpy(b + 48 - 4, "data", 4); /* inside the junk chunk when size >= 4 */
  return 52;
}

/* An AIFF file: FORM header, an 18-byte COMM chunk (mono 16-bit), an "APPL" chunk of size `size` holding 4 bytes,
 * then nothing. 54 bytes. */
static size_t aiff(uint8_t *b, uint32_t size) {
  memset(b, 0, 64);
  memcpy(b, "FORM", 4);
  put32(b + 4, 46, 1);
  memcpy(b + 8, "AIFF", 4);
  memcpy(b + 12, "COMM", 4);
  put32(b + 16, 18, 1);
  b[21] = 1;  /* channels */
  b[27] = 16; /* bits */
  b[28] = 0x40;
  b[29] = 0x0e; /* 44100 as an 80-bit extended */
  b[30] = 0xac;
  b[31] = 0x44;
  memcpy(b + 38, "APPL", 4);
  put32(b + 42, size, 1);
  return 54;
}

int main(void) {
  static const uint32_t sizes[] = {0xffffffffu, 0xfffffffeu, 0xfffffff8u, 0xfffffff4u, 0xffffffecu, 0x80000000u, 1000u};
  int fails = 0;
  for (int kind = 0; kind < 2; ++kind) {
    for (size_t i = 0; i < sizeof sizes / sizeof sizes[0]; ++i) {
      uint8_t b[64];
      const size_t n = kind == 0 ? wave(b, sizes[i]) : aiff(b, sizes[i]);
      pdlang_table_buf t = {NULL, 0};
      pdlang_load_result r;
      last[0] = 0;
      const int32_t rc = pdlang_sf_decode(b, n, NULL, "x", 0, UINT32_MAX, 1, &t, &r, no_alloc, keep, NULL);
      if (rc != 1 || r.frames != 0 || t.data != NULL || !strstr(last, "unknown header format")) {
        printf("FAIL %s chunk size 0x%08x: rc %d frames %u post '%s'\n", kind == 0 ? "WAVE" : "AIFF",
               (unsigned)sizes[i], (int)rc, (unsigned)r.frames, last);
        ++fails;
      }
    }
  }
  if (!fails) printf("sf_chunk_test: PASS (%d cases)\n", (int)(2 * sizeof sizes / sizeof sizes[0]));
  return fails ? 1 : 0;
}
