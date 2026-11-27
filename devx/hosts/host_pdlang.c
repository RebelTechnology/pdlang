/*
 * DevX suite host for pdlang objects (docs/STATE-ABI.md): the "user's own application".
 * Written by the suite, not by pdlang; it links against `pdlang render-emit-ctx` output.
 *
 *   host_pdlang [mode]
 *
 * mode (default "render"):
 *   render      allocate pdlang_ctx_size() bytes (16-byte aligned), pdlang_init, 64 blocks of 64 frames.
 *   no-init     the same, but never call pdlang_init (host misuse).
 *   small-ctx   allocate pdlang_ctx_size() - 16 bytes, placed against a PROT_NONE guard page
 *               (host misuse: ctx too small; any write past the end faults at once).
 *   short-out   one output buffer of n floats, placed against a guard page, split as if it held both
 *               channels: out[1] = its end (host misuse: the right channel has no buffer).
 *   zero-block  pdlang_process with n = 0 (host misuse: the ABI requires n >= 1).
 *
 * Output (stdout): one line "host: mode=<m> frames=<f> nonfinite=<k> first_nonfinite=<frame|-> peak=<p>".
 * Exit status: 0 = ran and every output sample finite; 3 = ran and a sample was NaN / inf.
 * A crash is left to the OS (SIGSEGV -> 139 through a shell). No other output: the suite does not
 * add checks the tool did not give the user.
 */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

extern int32_t pdlang_ctx_size(void);
extern void pdlang_init(void *ctx, double sr);
extern void pdlang_process(void *ctx, float *const *out, int32_t n);

/* [p, p+usable) ends exactly at a PROT_NONE page, so the first byte past it faults. */
static void *guarded(size_t usable) {
  size_t ps = (size_t)sysconf(_SC_PAGESIZE);
  size_t pages = (usable + ps - 1) / ps + 1;
  unsigned char *base = mmap(NULL, pages * ps, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  if (base == MAP_FAILED) { perror("mmap"); exit(70); }
  if (mprotect(base + (pages - 1) * ps, ps, PROT_NONE) != 0) { perror("mprotect"); exit(70); }
  return base + (pages - 1) * ps - usable;
}

int main(int argc, char **argv) {
  const char *mode = argc > 1 ? argv[1] : "render";
  const int bs = 64, nblk = 64;
  const double sr = 48000.0;
  size_t csz = (size_t)pdlang_ctx_size();
  void *ctx;
  float *out;
  int n = bs;
  if (!strcmp(mode, "small-ctx")) {
    /* 16 bytes less than pdlang_ctx_size() asks for: always smaller than the state pdlang_init writes
     * (the size is the used bytes rounded UP to 16), so the first write past the end faults. */
    ctx = guarded(csz >= 16 ? csz - 16 : 0);
  } else {
    ctx = aligned_alloc(16, csz);
    if (!ctx) return 71;
    memset(ctx, 0xA5, csz);
  }
  if (!strcmp(mode, "short-out")) out = guarded((size_t)bs * sizeof(float));
  else out = malloc((size_t)2 * bs * sizeof(float));
  if (!out) return 71;
  if (!strcmp(mode, "zero-block")) n = 0;
  if (strcmp(mode, "no-init") != 0) pdlang_init(ctx, sr);
  long frames = 0, bad = 0, first = -1;
  float peak = 0.f;
  /* L, R: the two halves of out ([bs L][bs R]); in short-out mode the right half is past the guard. */
  float *const ch[2] = {out, out + bs};
  for (int b = 0; b < nblk; b++) {
    pdlang_process(ctx, ch, n);
    for (int i = 0; i < n; i++, frames++) {
      float l = out[i];
      if (!isfinite(l)) { if (!bad) first = frames; bad++; }
      else if (fabsf(l) > peak) peak = fabsf(l);
    }
  }
  printf("host: mode=%s frames=%ld nonfinite=%ld first_nonfinite=", mode, frames, bad);
  if (first >= 0) printf("%ld", first); else printf("-");
  printf(" peak=%g\n", (double)peak);
  return bad ? 3 : 0;
}
