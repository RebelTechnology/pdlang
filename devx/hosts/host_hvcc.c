/*
 * DevX suite host for hvcc-generated code (Heavy C API): the "user's own application".
 * Written by the suite, not by hvcc. Build it with the names hvcc generated for -n <name>:
 *
 *   cc -I out/c -DHV_HDR='"Heavy_<name>.h"' -DHV_NEW=hv_<name>_new -DHV_FREE=hv_<name>_free \
 *      -c host_hvcc.c
 *
 *   host_hvcc [mode]
 *
 * mode (default "render"):
 *   render      hv_<name>_new(48000), 64 blocks of 64 frames through hv_processInline.
 *   short-out   the output buffer holds n floats, not nOut*n, placed against a guard page (host misuse).
 *   zero-block  hv_processInline with n = 0 (host misuse).
 * (no-init / small-ctx do not exist for hvcc: the library allocates and initialises the context in
 *  hv_<name>_new. The scenarios record them as N/A.)
 *
 * Output and exit status are the same as host_pdlang.c: one "host:" line; 0 = all finite, 3 = NaN / inf.
 */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include HV_HDR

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
  HeavyContextInterface *c = HV_NEW(48000.0);
  if (!c) { fprintf(stderr, "host: context creation failed\n"); return 72; }
  const int nout = hv_getNumOutputChannels(c);
  float *out;
  int n = bs;
  if (!strcmp(mode, "short-out")) out = guarded((size_t)bs * sizeof(float));
  else out = malloc((size_t)(nout > 0 ? nout : 1) * bs * sizeof(float));
  if (!out) return 71;
  if (!strcmp(mode, "zero-block")) n = 0;
  long frames = 0, bad = 0, first = -1;
  float peak = 0.f;
  for (int b = 0; b < nblk; b++) {
    hv_processInline(c, NULL, out, n);
    for (int i = 0; i < n; i++, frames++) {
      float l = out[i];
      if (!isfinite(l)) { if (!bad) first = frames; bad++; }
      else if (fabsf(l) > peak) peak = fabsf(l);
    }
  }
  printf("host: mode=%s frames=%ld nonfinite=%ld first_nonfinite=", mode, frames, bad);
  if (first >= 0) printf("%ld", first); else printf("-");
  printf(" peak=%g\n", (double)peak);
  HV_FREE(c);
  return bad ? 3 : 0;
}
