/*
 * The reference implementation of pdlang_host_load (docs/STATE-ABI.md "Sound files", docs/DESIGN-soundfiler.md 2):
 * the host side of a load-time [soundfiler read] that the object does not embed. Other hosts copy it.
 *
 *   pdlang_sf_decode   decodes a WAVE or AIFF file held in memory, as Pd 0.56-5's soundfiler_read does
 *                      (src/d_soundfile.c:1355-1497): the tables, the posts and the result. Portable C: no file I/O;
 *                      it allocates only for a -resize read (through the alloc callback).
 *   pdlang_host_load   reads <PDLANG_FILE_DIR>/<dir><name> (PDLANG_FILE_DIR unset: the current folder) into memory
 *                      and calls pdlang_sf_decode, posting through pdlang_host_print_str and allocating with malloc.
 *                      The buffers stay allocated until pdlang_sf_release (the host releases the ctx).
 *
 * The samples become floats as Pd's do (B11): 16 and 24 bit integers are (bytes << 24 / 16 / 8) * 2^-31, 32-bit
 * samples are IEEE floats. The decoder reads WAVE PCM 16 / 24 bit and float 32 (WAVE_FORMAT_EXTENSIBLE around them),
 * AIFF 16 / 24 bit and AIFC NONE / sowt / fl32; crates/pdlang-driver/src/driver/soundfile.rs is the compiler's
 * decoder of the same files (-fembed-files), and the two give the same floats. Any other file fails the read with
 * Pd's "unknown header format", "bad header format" or "unsupported sample format".
 */
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "pdlang.h"

#ifdef __cplusplus
extern "C" {
#endif

/* An allocator for the points of a -resize read: n floats, or NULL. */
typedef float *(*pdlang_sf_alloc_fn)(void *user, uint32_t n);
/* A console line of Pd's ("error: ...", "warning: ..."). */
typedef void (*pdlang_sf_post_fn)(void *user, const char *line);

typedef struct {
  uint32_t channels, bytes_per_sample, sample_rate, header_size;
  int is_float, big_endian;
  uint64_t byte_limit;
} sf_format;

static uint32_t rd_u16le(const uint8_t *b) { return (uint32_t)b[0] | (uint32_t)b[1] << 8; }
static uint32_t rd_u32le(const uint8_t *b) {
  return (uint32_t)b[0] | (uint32_t)b[1] << 8 | (uint32_t)b[2] << 16 | (uint32_t)b[3] << 24;
}
static uint32_t rd_u16be(const uint8_t *b) { return (uint32_t)b[0] << 8 | (uint32_t)b[1]; }
static uint32_t rd_u32be(const uint8_t *b) {
  return (uint32_t)b[0] << 24 | (uint32_t)b[1] << 16 | (uint32_t)b[2] << 8 | (uint32_t)b[3];
}

#define SF_UNKNOWN "unknown header format"
#define SF_MALFORMED "bad header format"
#define SF_SAMPLEFMT "unsupported sample format"

/* d_soundfile_wave.c: the chunks up to "data". NULL on success, else Pd's text. */
static const char *sf_wave(const uint8_t *b, size_t n, sf_format *f) {
  size_t at = 12;
  int have_fmt = 0;
  for (;;) {
    if (at + 8 > n) return SF_UNKNOWN;
    const uint8_t *id = b + at;
    const uint32_t size = rd_u32le(b + at + 4);
    if (!memcmp(id, "fmt ", 4)) {
      const size_t c = at + 8;
      if (c + 16 > n) return SF_UNKNOWN;
      uint32_t tag = rd_u16le(b + c);
      const uint32_t channels = rd_u16le(b + c + 2), sr = rd_u32le(b + c + 4), bits = rd_u16le(b + c + 14);
      if (tag == 0xfffe) {
        if (size == 16) return SF_SAMPLEFMT;
        if (c + 26 > n) return SF_UNKNOWN;
        tag = rd_u16le(b + c + 24);
      }
      if (tag != 1 && tag != 3) return SF_SAMPLEFMT;
      const uint32_t bps = bits / 8;
      if (!(bps == 2 || bps == 3 || (bps == 4 && tag == 3))) return SF_SAMPLEFMT;
      if (channels == 0) return SF_MALFORMED;
      f->channels = channels;
      f->bytes_per_sample = bps;
      f->sample_rate = sr;
      f->is_float = tag == 3;
      have_fmt = 1;
    } else if (!memcmp(id, "data", 4)) {
      if (!have_fmt) return SF_MALFORMED;
      f->big_endian = 0;
      f->header_size = (uint32_t)(at + 8);
      f->byte_limit = size + (size & 1u);
      return NULL;
    }
    /* A chunk past the end has no next chunk (and at + 8 + size could wrap a 32-bit size_t). */
    if (size > n - at - 8) return SF_UNKNOWN;
    size_t next = at + 8 + size;
    at = next + (next & 1u);
  }
}

/* The 80-bit extended sample rate as Pd reads it (d_soundfile_aiff.c aiff_getsamplerate). */
static uint32_t sf_aiff_rate(const uint8_t *s) {
  uint32_t mantissa = rd_u32be(s + 2), last = 0;
  uint8_t exponent = (uint8_t)(30 - s[1]);
  while (exponent > 0) {
    exponent--;
    last = mantissa;
    mantissa >>= 1;
  }
  if (last & 1u) mantissa++;
  return mantissa;
}

/* d_soundfile_aiff.c: the chunks up to "SSND". */
static const char *sf_aiff(const uint8_t *b, size_t n, sf_format *f) {
  int aifc;
  if (!memcmp(b + 8, "AIFF", 4)) aifc = 0;
  else if (!memcmp(b + 8, "AIFC", 4)) aifc = 1;
  else return SF_UNKNOWN;
  size_t at = 12;
  int have_comm = 0;
  for (;;) {
    if (at + 8 > n) return SF_UNKNOWN;
    const uint8_t *id = b + at;
    const uint32_t size = rd_u32be(b + at + 4);
    const size_t c = at + 8;
    if (!memcmp(id, "COMM", 4)) {
      if (c + 18 > n) return SF_UNKNOWN;
      const uint32_t channels = rd_u16be(b + c), bits = rd_u16be(b + c + 6);
      uint32_t bps;
      switch (bits) {
        case 16: bps = 2; break;
        case 24: bps = 3; break;
        case 32: bps = 4; break;
        default: return SF_SAMPLEFMT;
      }
      int big = 1, fl = 0;
      if (aifc) {
        if (c + 22 > n) return SF_UNKNOWN;
        const uint8_t *k = b + c + 18;
        if (!memcmp(k, "NONE", 4)) {
        } else if (!memcmp(k, "sowt", 4)) {
          big = 0;
        } else if (!memcmp(k, "fl32", 4) || !memcmp(k, "FL32", 4)) {
          if (bps != 4) return SF_MALFORMED;
          fl = 1;
        } else {
          return SF_SAMPLEFMT;
        }
      }
      if (bps == 4 && !fl) return SF_SAMPLEFMT;
      if (channels == 0) return SF_MALFORMED;
      f->channels = channels;
      f->bytes_per_sample = bps;
      f->sample_rate = sf_aiff_rate(b + c + 8);
      f->big_endian = big;
      f->is_float = fl;
      have_comm = 1;
    } else if (!memcmp(id, "SSND", 4)) {
      if (!have_comm) return SF_MALFORMED;
      f->header_size = (uint32_t)(at + 16);
      f->byte_limit = size >= 8 ? size - 8 : 0;
      return NULL;
    } else if (!memcmp(id, "CSND", 4)) {
      return SF_SAMPLEFMT;
    }
    /* As in sf_wave: a chunk past the end has no next chunk. */
    if (size > n - at - 8) return SF_UNKNOWN;
    size_t next = at + 8 + size;
    at = next + (next & 1u);
  }
}

static float sf_sample(const uint8_t *s, const sf_format *f) {
  const double scale = 1.0 / (1024.0 * 1024.0 * 1024.0 * 2.0);
  const int be = f->big_endian;
  if (f->bytes_per_sample == 2 && !f->is_float) {
    const uint32_t hi = be ? s[0] : s[1], lo = be ? s[1] : s[0];
    return (float)(scale * (double)(int32_t)(hi << 24 | lo << 16));
  }
  if (f->bytes_per_sample == 3 && !f->is_float) {
    const uint32_t hi = be ? s[0] : s[2], mid = s[1], lo = be ? s[2] : s[0];
    return (float)(scale * (double)(int32_t)(hi << 24 | mid << 16 | lo << 8));
  }
  const uint32_t w = be ? rd_u32be(s) : rd_u32le(s);
  float v;
  memcpy(&v, &w, sizeof v);
  return v;
}

static void sf_post(pdlang_sf_post_fn post, void *user, const char *fmt, const char *a, uint64_t x, uint64_t y) {
  char line[1024];
  snprintf(line, sizeof line, fmt, a, (unsigned long long)x, (unsigned long long)y);
  if (post) post(user, line);
}


/* Pd's soundfiler_read from the opened file to done: on the file's bytes (bytes == NULL: the open failed with
 * open_error, e.g. strerror(ENOENT)). name is the read's file name as Pd posts it. Returns 0 if the tables were
 * written, 1 if nothing changed; result is set in every case. */
int32_t pdlang_sf_decode(const uint8_t *bytes, size_t n, const char *open_error, const char *name, uint32_t skip,
                         uint32_t max_frames, int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result,
                         pdlang_sf_alloc_fn alloc, pdlang_sf_post_fn post, void *user) {
  memset(result, 0, sizeof *result);
  sf_format f;
  memset(&f, 0, sizeof f);
  const char *why = open_error;
  if (!why) {
    if (n >= 12 && !memcmp(bytes, "RIFF", 4) && !memcmp(bytes + 8, "WAVE", 4)) why = sf_wave(bytes, n, &f);
    else if (n >= 12 && !memcmp(bytes, "FORM", 4)) why = sf_aiff(bytes, n, &f);
    else why = SF_UNKNOWN;
  }
  if (why) {
    /* B4 / B5: Pd's line; info 0 0 0 0 l, frames 0; no table changes. */
    char line[1024];
    snprintf(line, sizeof line, "error: [soundfiler] read: %s: %s", name, why);
    if (post) post(user, line);
    return 1;
  }
  result->sample_rate = (float)f.sample_rate;
  result->header_size = (int32_t)f.header_size;
  result->channels = (int32_t)f.channels;
  result->bytes_per_sample = (int32_t)f.bytes_per_sample;
  result->big_endian = f.big_endian;
  const uint64_t bpf = (uint64_t)f.channels * f.bytes_per_sample;
  const uint64_t skip_bytes = (uint64_t)skip * bpf;
  const uint64_t limit = f.byte_limit > skip_bytes ? f.byte_limit - skip_bytes : 0;
  uint64_t framesinfile = limit / bpf;
  const uint64_t start = (uint64_t)f.header_size + skip_bytes;
  const uint64_t avail = n > start ? (n - start) / bpf : 0;
  const int resize = ntables > 0 && tables[0].data == NULL;
  uint64_t finalsize;
  if (resize) {
    if (framesinfile > max_frames) {
      /* B3: posted before the resize. */
      char line[128];
      snprintf(line, sizeof line, "error: [soundfiler] read: truncated to %lu elements", (unsigned long)max_frames);
      if (post) post(user, line);
      framesinfile = max_frames;
    }
    if (framesinfile == 0) {
      /* B13: garray_resize_long makes 1 point, which is not the file's length: the read fails. */
      if (post) post(user, "error: [soundfiler] read: resize failed");
      return 1;
    }
    finalsize = framesinfile;
  } else {
    finalsize = ntables > 0 ? tables[0].capacity : UINT64_MAX;
    if (finalsize == 0) finalsize = UINT64_MAX;
    if (finalsize > framesinfile) finalsize = framesinfile;
  }
  if (ntables == 0) {
    /* B9: the header's frame count, nothing read. */
    result->frames = (uint32_t)finalsize;
    return 0;
  }
  if (resize) {
    for (int32_t i = 0; i < ntables; ++i) {
      float *p = alloc ? alloc(user, (uint32_t)finalsize) : NULL;
      if (!p) {
        if (post) post(user, "error: [soundfiler] read: resize failed");
        for (int32_t j = 0; j < i; ++j) tables[j].data = NULL, tables[j].capacity = 0;
        result->frames = 0;
        return 1;
      }
      tables[i].data = p;
      tables[i].capacity = (uint32_t)finalsize;
    }
  }
  const uint64_t framesread = finalsize < avail ? finalsize : avail;
  for (int32_t i = 0; i < ntables; ++i) {
    float *t = tables[i].data;
    const uint64_t cap = tables[i].capacity;
    uint64_t j = 0;
    if ((uint32_t)i < f.channels) {
      for (; j < framesread && j < cap; ++j)
        t[j] = sf_sample(bytes + start + j * bpf + (uint64_t)i * f.bytes_per_sample, &f);
    }
    for (; j < cap; ++j) t[j] = 0.0f;
  }
  if (resize && framesread < finalsize)
    sf_post(post, user, "warning: soundfile %s header promised %llu points but file was truncated to %llu", name,
            finalsize, framesread);
  result->frames = (uint32_t)framesread;
  return 0;
}

/* The buffers pdlang_host_load allocated, freed by pdlang_sf_release. */
static float **g_bufs = NULL;
static size_t g_nbufs = 0;

static float *sf_malloc(void *user, uint32_t n) {
  (void)user;
  float **grown = (float **)realloc(g_bufs, (g_nbufs + 1) * sizeof *g_bufs);
  if (!grown) return NULL;
  g_bufs = grown;
  float *p = (float *)malloc((size_t)(n ? n : 1) * sizeof(float));
  if (p) g_bufs[g_nbufs++] = p;
  return p;
}

static void sf_print(void *user, const char *line) { pdlang_host_print_str(user, 0, line); }

/* Release every buffer pdlang_host_load allocated (after the last ctx that uses them is released). */
void pdlang_sf_release(void) {
  for (size_t i = 0; i < g_nbufs; ++i) free(g_bufs[i]);
  free(g_bufs);
  g_bufs = NULL;
  g_nbufs = 0;
}

int32_t pdlang_host_load(void *ctx, const char *dir, const char *name, uint32_t skip, uint32_t max_frames,
                         int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result) {
  const char *base = getenv("PDLANG_FILE_DIR");
  char path[4096];
  if (name[0] == '/') snprintf(path, sizeof path, "%s", name);
  else snprintf(path, sizeof path, "%s%s%s%s", base ? base : "", base && *base ? "/" : "", dir, name);
  FILE *fp = fopen(path, "rb");
  if (!fp) return pdlang_sf_decode(NULL, 0, strerror(errno), name, skip, max_frames, ntables, tables, result,
                                   sf_malloc, sf_print, ctx);
  uint8_t *bytes = NULL;
  size_t n = 0, cap = 0;
  for (;;) {
    if (n == cap) {
      cap = cap ? 2 * cap : 65536;
      uint8_t *g = (uint8_t *)realloc(bytes, cap);
      if (!g) break;
      bytes = g;
    }
    const size_t k = fread(bytes + n, 1, cap - n, fp);
    if (k == 0) break;
    n += k;
  }
  fclose(fp);
  const int32_t rc = pdlang_sf_decode(bytes ? bytes : (const uint8_t *)"", n, bytes ? NULL : strerror(ENOMEM), name,
                                      skip, max_frames, ntables, tables, result, sf_malloc, sf_print, ctx);
  free(bytes);
  return rc;
}

#ifdef __cplusplus
}
#endif
