Cycle 53 (w1-sigctl) probes. Goldens HAND-WRITTEN from the quoted hvcc code (../hvcc_quotes.txt) BEFORE any run.
48 kHz, 1024-sample blocks ([O3]/[O4], tests/src/test_control.c). `phasor~ 375` (no input = __phasor_k~f):
inc = (hv_int32_t)(375 * 2^32 / 48000) = 2^25 exactly, phase_n = n * 2^25 mod 2^32, out = bits((phase >> 9) | 0x3F800000)
- 1.0f = (n mod 128) / 128 EXACTLY (HvSignalPhasor.h HV_SIMD_NONE). ms2samples(ms) = (u32)(ms * 48000 / 1000.0).
 p53a (--probe-it 2) snapshot~ of phasor~ 375. Two bangs at ts 0 (t outlets 4, 3) set ONE o->i [N2/N3]: ONE output,
      value at sample 0 = 0, stamped 0 + 1 = 1 (1/48 ms = 0.021). del 5 -> sample 240 -> (240 mod 128)/128 = 0.875 @ 241;
      `del 5.03` (241.44 -> 241) bangs `print Q` @ 241 and was queued at the loadbang, BEFORE the snapshot output that is
      scheduled during chunk 240 [O1, FIFO]: Q first. del 21.32 (21.3199997f * 48 = 1023.36 -> 1023) -> 127/128 = 0.9921875
      (%g 0.992188) @ 1024 = the first sample of block 2 (a block boundary).
 p53b (--probe)      threshold~ 0.5 2 0.25 0 on phasor~ 375, crossing both ways inside one block [T4]: trigger debounce
      (int)(2.0f * 48000.0 / 1000.0f) = 96 samples, rest debounce 0. trig @64 (1.333); samples 128..159 are below 0.25 but
      the counter is still > 0 (it reaches 0 at 160, where 0.25 is not < 0.25), so rest @256 (5.333); trig @320 (6.667),
      rest @512 (10.667), trig @576 (12.000), rest @768 (16.000), trig @832 (17.333); rest @1024 is outside the block.
      No loadbang: the threshold~ alone engages the control plan.
 p53c (--probe)      threshold~ right inlet + `set` + a del-driven sig~. ts 0: `1` -> inlet 1: state 1, counter 0 [T3];
      `set 0 0 100 0` -> inlet 0 -> __switchcase set -> slice 1 1 -> ONE element -> sSchmitt inlet 1 needs >= 4: a NO-OP
      [T1 T2 T3] (were it applied, tVal 0 / rVal 100 would print rest @0 then trig one sample later). sample 0: sig~ 0 < 0.5
      -> rest @0; del 1 (48): sig~ 0.75 >= 0.7 -> trig @48 (1.000); del 1 more (96): 0.4 < 0.5 -> rest @96 (2.000).
 p53d (--probe)      a `pd sub` whose `inlet~` carries BOTH a phasor~ signal and the message `go` [L1-L3]: the message goes to
      the control outlet 1 only -> t b a: `print M` go @0, then del 2 -> snapshot~ at sample 96 -> 96/128 = 0.75 @ 97 (2.021).
 n53  NEGATIVE (--probe-it-fail 2): p53a's patch with a golden that stamps each snapshot output at its bang sample (no +1)
      and 1023 as 21.312: must be rejected.
 p53e (golden hand-written before its first run) a `pd sub` whose `inlet~` has NO incident signal: outlet 0 is then a
      CONTROL outlet [L3]; my golden followed `for outlet in self.outlet_connections` (print A, outlet 0, first). MEASURED
      (logs/ctlvec_probes_with_p53e.log, logs/refusals_hvcc.log): hvcc prints ONLY `B: hi` (and `Z: 0`): outlet 0's print NEVER
      fires, i.e. hvcc keeps outlet 0 a signal outlet (pd2hv types it `~f>`, PdLetObject [L1]) even with no incident
      signal, and HIrInlet skips it (`c.is_control` false) — the `-->` branch of _resolved_outlet_type is not what decides. Not chased: the shape is now REFUSED (corpus-errors r53_08, the same
      patch; logs/refusals_hvcc.log has hvcc's trace) and p53e is no longer a probe row.
