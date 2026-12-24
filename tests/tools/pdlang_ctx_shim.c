/*
 * pdlang persistent-state ABI render shim.
 * NON-DSP glue only: the DSP is pdlang's emitted LLVM IR in `pdlang_init` /
 * `pdlang_process` (linked object, `pdlang render-emit-ctx`). See
 * docs/STATE-ABI.md.
 *
 * Same argv contract and on-disk geometry as tests/tools/pdlang_render_shim.c:
 *   <exe> <out.f32> <sampleRate> <blockSize> <numBlocks>
 * writes, per block, [blockSize L][blockSize R], numBlocks times.
 *
 * DEFAULT path (what harness.py --candidate runs): one 16-byte-aligned
 * aligned_alloc of pdlang_ctx_size() bytes (pre-filled with 0xA5 garbage so a cell
 * pdlang_init forgot to initialise shows up), pdlang_init once, then
 * pdlang_process per block b, its channel pointers {out + 2*bs*b, out + 2*bs*b + bs}.
 *
 * Optional verification modes (env, evidence only; never the default):
 *   PDLANG_CTX_PARTITION="1,7,64,480,13"  render the same bs*numBlocks samples
 *       per channel with block sizes cycling through the list (last chunk
 *       clipped), then reassemble into the standard [L bs][R bs] file.
 *   PDLANG_CTX_MODE=two     two ctx instances, process calls interleaved
 *       A,B,A,B,..; writes A to <out.f32> and B to <out.f32>.b.
 *   PDLANG_CTX_MODE=reinit  render the whole file once, pdlang_init the SAME
 *       ctx again, render again; writes the SECOND render (first -> .first).
 *   PDLANG_CTX_MODE=broken  DELIBERATELY WRONG candidate for the discrimination
 *       check: pdlang_init before EVERY block (state not persisted).
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Defined by pdlang's emitted object (real LLVM IR). */
extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
extern void pdlang_process(void *ctx, float *const *out, int32_t n);

/* One process call into a planar block: n samples of L at blk, then n of R. */
static void process_planar(void *ctx, float *blk, int32_t n) {
  float *const ch[2] = {blk, blk + n};
  pdlang_process(ctx, ch, n);
}

/* The print hook a module with a `print` op imports
 * (docs/STATE-ABI.md "Control output"). The signal shims only render audio, so
 * this writes ONE diagnostic line per call to STDERR -- never stdout (the sweep
 * parses this shim's stdout), never the audio buffer. The print TRACE is gated
 * by tests/tools/pdlang_print_shim.c (control_vectors.py --pdlang). Weak, so a host object with
 * its own hook wins. */
__attribute__((weak)) void pdlang_host_print(void *ctx, const char *label, uint32_t ts,
                                             const void *atoms, int32_t n) {
  (void)ctx; (void)atoms;
  fprintf(stderr, "pdlang_host_print: label=%s ts=%u n=%d\n", label ? label : "(null)",
          (unsigned)ts, (int)n);
}

/* The text hook of a module with a `print~` (docs/STATE-ABI.md): one diagnostic line per call to STDERR, never the audio
 * buffer. Weak, so a host object with its own hook wins. */
__attribute__((weak)) void pdlang_host_print_str(void *ctx, uint32_t ts, const char *s) {
  (void)ctx; (void)s;
  fprintf(stderr, "pdlang_host_print_str: ts=%u\n", (unsigned)ts);
}

static void *new_ctx(void) {
  /* pdlang_ctx_size() is always a whole number of 16-byte units, so C11
   * aligned_alloc is valid (glibc, wasi-libc and newlib all provide it). */
  size_t sz = (size_t)pdlang_ctx_size();
  void *c = aligned_alloc(16, sz);
  if (!c) return NULL;
  memset(c, 0xA5, sz); /* garbage: pdlang_init must initialise every cell */
  return c;
}

static int write_f32(const char *path, const float *buf, size_t total) {
  FILE *f = fopen(path, "wb");
  if (!f) { fprintf(stderr, "cannot open %s\n", path); return 5; }
  if (fwrite(buf, sizeof(float), total, f) != total) {
    fprintf(stderr, "short write\n"); fclose(f); return 6;
  }
  fclose(f);
  return 0;
}

/* Standard per-block render of nblk blocks of bs into buf. */
static void render_blocks(void *ctx, float *buf, int bs, int nblk) {
  for (int b = 0; b < nblk; ++b) process_planar(ctx, buf + (size_t)2 * bs * b, bs);
}

int main(int argc, char **argv) {
  if (argc < 5) {
    fprintf(stderr, "usage: %s <out.f32> <sampleRate> <blockSize> <numBlocks>\n", argv[0]);
    return 2;
  }
  const char *outPath = argv[1];
  const double sr = atof(argv[2]);
  const int bs = atoi(argv[3]);
  const int nblk = atoi(argv[4]);
  if (bs <= 0 || nblk <= 0) { fprintf(stderr, "bad geometry\n"); return 3; }

  const size_t total = 2 * (size_t)bs * (size_t)nblk;
  float *buf = (float *)malloc(total * sizeof(float));
  void *ctx = new_ctx();
  if (!buf || !ctx) { fprintf(stderr, "oom\n"); return 4; }

  const char *mode = getenv("PDLANG_CTX_MODE");
  const char *part = getenv("PDLANG_CTX_PARTITION");
  int rc = 0;

  if (part && *part) {
    /* Irregular partition: chunk sizes cycle through the list. */
    int sizes[64], ns = 0;
    char *tmp = strdup(part);
    for (char *t = strtok(tmp, ","); t && ns < 64; t = strtok(NULL, ",")) {
      int v = atoi(t);
      if (v <= 0) { fprintf(stderr, "bad partition entry %s\n", t); return 3; }
      sizes[ns++] = v;
    }
    free(tmp);
    if (ns == 0) { fprintf(stderr, "empty partition\n"); return 3; }
    const size_t per = (size_t)bs * (size_t)nblk;
    float *L = malloc(per * sizeof(float)), *R = malloc(per * sizeof(float));
    if (!L || !R) { fprintf(stderr, "oom\n"); return 4; }
    pdlang_init(ctx, sr);
    size_t pos = 0; int k = 0; long calls = 0;
    while (pos < per) {
      size_t c = (size_t)sizes[k++ % ns];
      if (c > per - pos) c = per - pos;
      float *const ch[2] = {L + pos, R + pos}; /* straight into each channel's buffer */
      pdlang_process(ctx, ch, (int32_t)c);
      pos += c; ++calls;
    }
    for (int b = 0; b < nblk; ++b) {
      memcpy(buf + (size_t)2 * bs * b, L + (size_t)bs * b, bs * sizeof(float));
      memcpy(buf + (size_t)2 * bs * b + bs, R + (size_t)bs * b, bs * sizeof(float));
    }
    printf("partition=%s process_calls=%ld\n", part, calls);
    free(L); free(R);
  } else if (mode && strcmp(mode, "two") == 0) {
    float *bufB = (float *)malloc(total * sizeof(float));
    void *ctxB = new_ctx();
    if (!bufB || !ctxB) { fprintf(stderr, "oom\n"); return 4; }
    pdlang_init(ctx, sr);
    pdlang_init(ctxB, sr);
    for (int b = 0; b < nblk; ++b) {
      process_planar(ctx, buf + (size_t)2 * bs * b, bs);
      process_planar(ctxB, bufB + (size_t)2 * bs * b, bs);
    }
    char pb[4096];
    snprintf(pb, sizeof pb, "%s.b", outPath);
    rc = write_f32(pb, bufB, total);
    printf("mode=two A==B: %s\n", memcmp(buf, bufB, total * sizeof(float)) == 0 ? "yes" : "NO");
    free(bufB); free(ctxB);
    if (rc) return rc;
  } else if (mode && strcmp(mode, "reinit") == 0) {
    float *first = (float *)malloc(total * sizeof(float));
    if (!first) { fprintf(stderr, "oom\n"); return 4; }
    pdlang_init(ctx, sr);
    render_blocks(ctx, first, bs, nblk);
    pdlang_init(ctx, sr); /* re-init a USED ctx */
    render_blocks(ctx, buf, bs, nblk);
    char pf[4096];
    snprintf(pf, sizeof pf, "%s.first", outPath);
    rc = write_f32(pf, first, total);
    printf("mode=reinit first==second: %s\n",
           memcmp(first, buf, total * sizeof(float)) == 0 ? "yes" : "NO");
    free(first);
    if (rc) return rc;
  } else if (mode && strcmp(mode, "broken") == 0) {
    for (int b = 0; b < nblk; ++b) {
      pdlang_init(ctx, sr); /* WRONG on purpose: state reset every block */
      process_planar(ctx, buf + (size_t)2 * bs * b, bs);
    }
    printf("mode=broken (state re-initialised per block)\n");
  } else {
    pdlang_init(ctx, sr);
    render_blocks(ctx, buf, bs, nblk);
  }

  rc = write_f32(outPath, buf, total);
  free(buf);
  free(ctx);
  if (rc) return rc;
  printf("OK ctx_size=%d channels=2 blockSize=%d numBlocks=%d samples=%zu bytes=%zu\n",
         (int)pdlang_ctx_size(), bs, nblk, total, total * sizeof(float));
  return 0;
}
