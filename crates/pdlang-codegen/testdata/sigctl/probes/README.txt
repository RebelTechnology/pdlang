Signal-to-control probe. Its golden is written from the quoted hvcc code (../hvcc_quotes.txt, labels [N..] / [O..]).
48 kHz, 1024-sample blocks ([O3]/[O4], tests/src/test_control.c). `phasor~ 375` (no input = __phasor_k~f):
inc = (hv_int32_t)(375 * 2^32 / 48000) = 2^25 exactly, phase_n = n * 2^25 mod 2^32, out = bits((phase >> 9) | 0x3F800000)
- 1.0f = (n mod 128) / 128 EXACTLY (HvSignalPhasor.h HV_SIMD_NONE). ms2samples(ms) = (u32)(ms * 48000 / 1000.0).
 p53a (--probe-it 2) snapshot~ of phasor~ 375. Two bangs at ts 0 (t outlets 4, 3) set ONE o->i [N2/N3]: ONE output,
      value at sample 0 = 0, stamped 0 + 1 = 1 (1/48 ms = 0.021). del 5 -> sample 240 -> (240 mod 128)/128 = 0.875 @ 241;
      `del 5.03` (241.44 -> 241) bangs `print Q` @ 241 and was queued at the loadbang, BEFORE the snapshot output that is
      scheduled during chunk 240 [O1, FIFO]: Q first. del 21.32 (21.3199997f * 48 = 1023.36 -> 1023) -> 127/128 = 0.9921875
      (%g 0.992188) @ 1024 = the first sample of block 2 (a block boundary).
      Read by src/lower/timed_delivery_tests.rs.
