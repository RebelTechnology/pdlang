/*
 * A minimal C host for a pdlang patch (docs/USER-GUIDE.md, "A host in C").
 *
 *   host <out.f32> <sampleRate> <blockSize> <numBlocks> <freqA> <freqB>
 *
 * Renders <numBlocks> blocks of <blockSize> frames of tone.pd at <sampleRate>. The host sets the
 * patch's host parameter "Freq" to <freqA> before the first block and to <freqB> before block
 * numBlocks/2, and writes every block to <out.f32> as raw 32-bit floats: the block's left channel,
 * then its right channel (the layout pdlang_process fills). The patch's [print Freq] reaches the
 * host through pdlang_host_print, which prints it on stdout.
 *
 * tone.h is written by `pdlang -emit-header`; it declares exactly the entry points of tone.o.
 * The contract behind each call is docs/STATE-ABI.md.
 */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "tone.h"

static double g_sr = 0;

/* The patch contains a [print], so the object calls this function and the host must define it
 * (the header lists it under "The host must define these"). ts_samples is the time of the message
 * in samples since pdlang_init. The host formats the text: the object never does. */
void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms,
                       int32_t n) {
  (void)ctx;
  printf("[@ %.3f] %s:", (double)(float)(1000.0 * (double)ts_samples / g_sr), label);
  for (int32_t i = 0; i < n; ++i) {
    if (atoms[i].type == 0)
      printf(" bang");
    else if (atoms[i].type == 1)
      printf(" %g", (double)atoms[i].f);
    else
      printf(" %s", atoms[i].s);
  }
  printf("\n");
}

/* Set the host parameter with the given hash. Returns 0 when the patch refused the message. */
static int set_param(void *ctx, uint32_t hash, float value) {
  /* delay_ms = 0: the message takes effect at the first sample of the next block. */
  return pdlang_send_message(ctx, hash, 0.0, &value, 1) == 1;
}

int main(int argc, char **argv) {
  if (argc != 7) {
    fprintf(stderr, "usage: %s <out.f32> <sampleRate> <blockSize> <numBlocks> <freqA> <freqB>\n",
            argv[0]);
    return 2;
  }
  const char *out_path = argv[1];
  const double sr = atof(argv[2]);
  const int bs = atoi(argv[3]);
  const int nblk = atoi(argv[4]);
  const float freq_a = (float)atof(argv[5]);
  const float freq_b = (float)atof(argv[6]);
  if (sr <= 0 || bs < 1 || nblk < 1) {
    fprintf(stderr, "bad sample rate, block size or block count\n");
    return 2;
  }
  g_sr = sr;

  /* 1. The host owns the state: pdlang_ctx_size() bytes, 16-byte aligned (a multiple of 16, so
   *    C11 aligned_alloc is valid). pdlang allocates nothing itself. */
  const size_t size = (size_t)pdlang_ctx_size();
  void *ctx = aligned_alloc(16, size);
  float *block = (float *)malloc(2 * (size_t)bs * sizeof(float));
  FILE *out = fopen(out_path, "wb");
  if (!ctx || !block || !out) {
    fprintf(stderr, "cannot allocate or open %s\n", out_path);
    return 3;
  }

  /* 2. Initialise before the first process call (this also resets all state). */
  pdlang_init(ctx, sr);

  /* 3. Read the parameter descriptor: the patch declares what the host may set. */
  uint32_t freq_hash = 0;
  int have_freq = 0;
  const int32_t nparams = pdlang_param_info(0, NULL); /* NULL: only the count */
  for (int32_t i = 0; i < nparams; ++i) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    printf("parameter %d: %s hash=0x%08X type=%d min=%g max=%g default=%g\n", (int)i, info.name,
           (unsigned)info.hash, (int)info.type, (double)info.min, (double)info.max,
           (double)info.def);
    if (info.type == 0 /* a parameter the host sends to */ && strcmp(info.name, "Freq") == 0) {
      freq_hash = info.hash;
      have_freq = 1;
    }
  }
  if (!have_freq) {
    fprintf(stderr, "the patch has no host parameter named Freq\n");
    return 4;
  }

  /* 4. Render. The host's parameter values are a contract: inside [min, max] from the descriptor. */
  double peak[2] = {0, 0};
  for (int b = 0; b < nblk; ++b) {
    if (b == 0 && !set_param(ctx, freq_hash, freq_a)) return 5;
    if (b == nblk / 2 && b != 0 && !set_param(ctx, freq_hash, freq_b)) return 5;
    pdlang_process(ctx, block, bs); /* block[0..bs) = left, block[bs..2*bs) = right */
    for (int ch = 0; ch < 2; ++ch)
      for (int j = 0; j < bs; ++j) {
        const double a = fabs((double)block[ch * bs + j]);
        if (a > peak[ch]) peak[ch] = a;
      }
    if (fwrite(block, sizeof(float), 2 * (size_t)bs, out) != 2 * (size_t)bs) {
      fprintf(stderr, "short write to %s\n", out_path);
      return 6;
    }
  }
  fclose(out);
  printf("rendered %d blocks of %d frames at %g Hz: ctx %zu bytes, peak L %.6f R %.6f\n", nblk, bs,
         sr, size, peak[0], peak[1]);
  free(block);
  free(ctx);
  return 0;
}
