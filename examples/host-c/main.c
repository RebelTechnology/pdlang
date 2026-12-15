/*
 * A minimal C host for a pdlang patch (docs/USER-GUIDE.md, "A host in C").
 *
 *   host <out.f32> <sampleRate> <blockSize> <numBlocks> <freqA> <freqB>
 *
 * Renders <numBlocks> blocks of <blockSize> frames of tone.pd at <sampleRate>. The host sets the
 * patch's host parameter "Freq" to <freqA> before the first block and to <freqB> before block
 * numBlocks/2, and writes every block to <out.f32> as raw 32-bit floats: the block's left channel,
 * then its right channel (the two channel buffers pdlang_process fills). The patch's [print Freq] reaches the
 * host through pdlang_host_print, which prints it on stdout.
 *
 * tone.h is written by `pdlang -emit-header`; it includes pdlang.h (the repo's include/, on the include path), which
 * declares the whole ABI, and lists the entry points tone.o defines and the hooks it calls. The contract behind each
 * call is docs/STATE-ABI.md. The program is C, and compiles as C++ too.
 */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "tone.h"

/* The ABI this host was written for: a pdlang.h of another version stops the build here. */
#if PDLANG_CTX_ABI != 3
#error "examples/host-c was written for pdlang ctx ABI 3"
#endif

static double g_sr = 0;

/* The patch contains a [print], so the object calls this function and the host must define it
 * (tone.h lists it under "The host must define these hooks"). ts_samples is the time of the message
 * in samples since pdlang_init. The host formats the text: the object never does. In C++ the definition is in an
 * extern "C" block, so it has the C name the object calls and must match pdlang.h's declaration. */
#ifdef __cplusplus
extern "C" {
#endif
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
#ifdef __cplusplus
}
#endif

#ifndef PDLANG_HOST_ONE_CTX
/* Place every block of the state with its own allocation, in the order a tiered host wants them
 * (hot block first, then control blocks, then the sample blocks smallest first: the first fit of
 * a heap with a small fast region then puts the most-touched memory there). blocks[i] is block i's
 * base, as pdlang_init_blocks expects; a plain malloc stands in for the host's allocator. Returns
 * 0 when an allocation fails (the blocks allocated so far are in blocks[], the rest NULL). */
static int place_blocks(void **blocks, int32_t n) {
  for (int32_t i = 0; i < n; ++i) blocks[i] = NULL;
  for (int32_t done = 0; done < n; ++done) {
    int32_t pick = -1;
    uint32_t pick_size = 0;
    for (int32_t i = 0; i < n; ++i) {
      pdlang_block_info_t info;
      if (blocks[i]) continue;
      pdlang_block_info(i, &info);
      /* rank: 0 hot, 1 control, 2 sample; within a rank the smaller block first */
      const int rank = i == 0 ? 0 : info.access == PDLANG_ACCESS_CONTROL ? 1 : 2;
      int pick_rank = 3;
      if (pick >= 0) {
        pdlang_block_info_t p;
        pdlang_block_info(pick, &p);
        pick_rank = pick == 0 ? 0 : p.access == PDLANG_ACCESS_CONTROL ? 1 : 2;
      }
      if (rank < pick_rank || (rank == pick_rank && info.size < pick_size)) {
        pick = i;
        pick_size = info.size;
      }
    }
    pdlang_block_info_t info;
    pdlang_block_info(pick, &info);
    /* size is a multiple of align, so C11 aligned_alloc is valid */
    blocks[pick] = aligned_alloc(info.align, info.size);
    if (!blocks[pick]) return 0;
  }
  return 1;
}
#endif

/* Set the host parameter at the given pdlang_param_info index. Returns 0 when the patch refused the message. */
static int set_param(void *ctx, int32_t index, float value) {
  pdlang_atom a;
  a.type = 1; /* a float */
  a.f = value;
  a.s = NULL;
  /* delay_ms = 0: the message takes effect at the first sample of the next block. */
  return pdlang_send(ctx, index, 0.0, &a, 1) == 1;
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

  /* 1. The host owns the state, one allocation per block. pdlang_block_info lists the blocks (block 0
   *    is the hot block); place_blocks allocates each with its size and 16-byte alignment. A patch
   *    with C externals also needs their heap, pdlang_heap_size() bytes at least (0 for this one:
   *    NULL is fine then). pdlang allocates nothing itself. (A host that wants one flat allocation
   *    calls pdlang_ctx_size() and pdlang_init(ctx, sr) instead, the heap included: the audio is the
   *    same bit for bit. Build with -DPDLANG_HOST_ONE_CTX for that form.) */
  const size_t size = (size_t)pdlang_ctx_size();
  const int32_t nblocks = pdlang_block_info(0, NULL); /* NULL: only the count */
#ifdef PDLANG_BLOCKS_ABI
  if (nblocks != PDLANG_NUM_BLOCKS) return 3; /* the header's compile-time table matches the object's */
#endif
#ifdef PDLANG_HOST_ONE_CTX
  void *ctx = aligned_alloc(16, size);
  int placed = ctx != NULL;
#else
  void **blocks = (void **)calloc((size_t)nblocks, sizeof(void *));
  const uint32_t heap_bytes = pdlang_heap_size();
  void *heap = heap_bytes ? aligned_alloc(16, heap_bytes) : NULL;
  int placed = blocks != NULL && place_blocks(blocks, nblocks) && (heap || !heap_bytes);
  void *ctx = placed ? blocks[0] : NULL; /* the instance handle every other call takes: the hot block */
#endif
  /* One buffer per output channel; here they are the two halves of one block so a block writes out
   * as left then right, but any two buffers of bs floats do. */
  float *block = (float *)malloc(2 * (size_t)bs * sizeof(float));
  float *const chans[2] = {block, block + bs}; /* chans[0] = left, chans[1] = right */
  FILE *out = fopen(out_path, "wb");
  if (!placed || !block || !out) {
    fprintf(stderr, "cannot allocate or open %s\n", out_path);
    return 3;
  }

  /* 2. Initialise before the first process call (this also resets all state). */
#ifdef PDLANG_HOST_ONE_CTX
  pdlang_init(ctx, sr);
#else
  pdlang_init_blocks((void *const *)blocks, sr, heap, heap_bytes);
#endif

  /* 3. Read the parameter descriptor: the patch declares what the host may set. */
  int32_t freq_index = -1;
  const int32_t nparams = pdlang_param_info(0, NULL); /* NULL: only the count */
  for (int32_t i = 0; i < nparams; ++i) {
    pdlang_param_info_t info;
    pdlang_param_info(i, &info);
    printf("parameter %d: %s type=%d min=%g max=%g default=%g\n", (int)i, info.name, (int)info.type,
           (double)info.min, (double)info.max, (double)info.def);
    if (info.type == 0 /* a parameter the host sends to */ && strcmp(info.name, "Freq") == 0) {
      freq_index = i; /* the index pdlang_send takes */
    }
  }
  if (freq_index < 0) {
    fprintf(stderr, "the patch has no host parameter named Freq\n");
    return 4;
  }

  /* 4. Render. The host's parameter values are a contract: inside [min, max] from the descriptor. */
  double peak[2] = {0, 0};
  for (int b = 0; b < nblk; ++b) {
    if (b == 0 && !set_param(ctx, freq_index, freq_a)) return 5;
    /* The same through pdlang.h's float-only wrapper (no ABI symbol: it builds float atoms for pdlang_send). */
    if (b == nblk / 2 && b != 0 && pdlang_send_message(ctx, freq_index, 0.0, &freq_b, 1) != 1) return 5;
    pdlang_process(ctx, chans, bs); /* writes bs frames into each channel's buffer */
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
#ifdef PDLANG_HOST_ONE_CTX
  free(ctx);
#else
  for (int32_t i = 0; i < nblocks; ++i) free(blocks[i]);
  free(blocks);
  free(heap);
#endif
  return 0;
}
