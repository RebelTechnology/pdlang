/*
 * pdlang parity-harness render driver (self-contained; no tinywav).
 *
 * Links against an hvcc-generated Heavy renderer (Heavy_heavy.h / HvHeavy.h).
 * Renders a fixed number of blocks from a patch that has NO signal inputs
 * (e.g. osc~ -> dac~) and writes the output as raw little-endian float32,
 * channel-major within each block (see the loop), to the path given in argv[1].
 *
 * Usage: render_driver <out.f32> <sampleRate> <blockSize> <numBlocks>
 *
 * RAW float32 (not WAV): the parity oracle compares float sample vectors,
 * so a header-less format needs no WAV reader and loses no precision.
 */
#include <stdio.h>
#include <stdlib.h>
#include "Heavy_heavy.h"

int main(int argc, const char *argv[]) {
  if (argc < 5) {
    fprintf(stderr, "usage: %s <out.f32> <sampleRate> <blockSize> <numBlocks>\n", argv[0]);
    return 2;
  }
  const char *outputPath = argv[1];
  const double sampleRate = atof(argv[2]);
  const int blockSize     = atoi(argv[3]);
  const int numBlocks     = atoi(argv[4]);

  HeavyContextInterface *context = hv_heavy_new(sampleRate);
  if (!context) { fprintf(stderr, "hv_heavy_new failed\n"); return 3; }

  const int nIn  = hv_getNumInputChannels(context);
  const int nOut = hv_getNumOutputChannels(context);
  if (nIn != 0) {
    fprintf(stderr, "driver supports input-less patches only (got %d in)\n", nIn);
    hv_heavy_free(context);
    return 4;
  }
  if (nOut < 1) { fprintf(stderr, "no output channels\n"); hv_heavy_free(context); return 5; }

  FILE *f = fopen(outputPath, "wb");
  if (!f) { fprintf(stderr, "cannot open %s\n", outputPath); hv_heavy_free(context); return 6; }

  float *out = (float *) malloc((size_t) nOut * blockSize * sizeof(float));
  if (!out) { fclose(f); hv_heavy_free(context); return 7; }

  for (int i = 0; i < numBlocks; ++i) {
    /* hv_processInline writes nOut buffers of blockSize, NON-interleaved:
       [ch0 block][ch1 block]... We write them straight through; the reader
       knows nOut + blockSize and interprets accordingly (channel-major). */
    hv_processInline(context, NULL, out, blockSize);
    size_t n = (size_t) nOut * blockSize;
    if (fwrite(out, sizeof(float), n, f) != n) {
      fprintf(stderr, "short write\n");
      free(out); fclose(f); hv_heavy_free(context); return 8;
    }
  }

  free(out);
  fclose(f);
  hv_heavy_free(context);
  /* report geometry on stdout so the harness can parse it deterministically */
  printf("OK channels=%d blockSize=%d numBlocks=%d samples=%d\n",
         nOut, blockSize, numBlocks, nOut * blockSize * numBlocks);
  return 0;
}
