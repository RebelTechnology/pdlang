/* tests/input.h: the suite's audio input, fed to adc~ by tests/host.c and tests/oracle/libpd_render.c alike.
 *
 * Two channels of INPUT_N deterministic frames, then silence. Every value is exact in binary32, so the
 * pdlang build and Pd read the same bits. The same signal as tests/tools/param_vectors.py adc_input_values():
 * L: a ramp -1 .. 127/128 crossing 0 at 128, a dc 0.25 (256..511), +1.0 at 512, -0.0 at 513, -1.0 at 514,
 * then ((37 i) mod 256 - 128) / 256. R: a falling ramp 0.5 .. -127/256 crossing 0 at 128, a dc -0.125
 * (256..511) with +1.0 at 300, then ((53 i + 17) mod 256 - 128) / 128.
 */
#ifndef PDLANG_TESTS_INPUT_H
#define PDLANG_TESTS_INPUT_H

#define INPUT_N 4096

/* Frame i of channel c (0 = L, 1 = R). */
static float test_input(long i, int c) {
  if (i < 0 || i >= INPUT_N) return 0.0f;
  if (c == 0) {
    if (i < 256) return (float)(i - 128) / 128.0f;
    if (i < 512) return 0.25f;
    if (i == 512) return 1.0f;
    if (i == 513) return -0.0f;
    if (i == 514) return -1.0f;
    return (float)((i * 37) % 256 - 128) / 256.0f;
  }
  if (i < 256) return (float)(128 - i) / 256.0f;
  if (i < 512) return i == 300 ? 1.0f : -0.125f;
  return (float)((i * 53 + 17) % 256 - 128) / 128.0f;
}

#endif
