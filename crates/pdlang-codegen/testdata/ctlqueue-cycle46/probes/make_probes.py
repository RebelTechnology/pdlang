"""Writes the cycle-46 w1-ctlqueue probes and their HAND-WRITTEN goldens (derived from the
quoted C / the model's rules in the fragment, BEFORE any run). Run once from the probes dir."""
import struct

P = {}
P['q1_metro_period_inlet_change'] = ("""#N canvas 0 0 400 300 10;
#X obj 10 10 loadbang;
#X obj 10 40 t b b;
#X obj 10 100 metro 3;
#X obj 10 130 f;
#X obj 60 160 + 1;
#X obj 10 190 print q1;
#X obj 100 70 del 7;
#X msg 100 100 2;
#X connect 0 0 1 0;
#X connect 1 1 6 0;
#X connect 1 0 2 0;
#X connect 6 0 7 0;
#X connect 7 0 2 1;
#X connect 2 0 3 0;
#X connect 3 0 4 0;
#X connect 4 0 3 1;
#X connect 3 0 5 0;
""", ["0.000 0", "3.000 1", "6.000 2", "9.000 3", "11.000 4", "13.000 5", "15.000 6", "17.000 7",
      "19.000 8", "21.000 9"], "q1")
P['q2_metro_stop_restart_by_dels'] = ("""#N canvas 0 0 400 300 10;
#X obj 10 10 loadbang;
#X obj 10 40 t b b b;
#X obj 10 100 metro 4;
#X obj 10 130 print M;
#X obj 100 70 del 6;
#X msg 100 100 stop;
#X obj 190 70 del 10;
#X connect 0 0 1 0;
#X connect 1 2 4 0;
#X connect 1 1 6 0;
#X connect 1 0 2 0;
#X connect 4 0 5 0;
#X connect 5 0 2 0;
#X connect 6 0 2 0;
#X connect 2 0 3 0;
""", ["0.000 bang", "4.000 bang", "10.000 bang", "14.000 bang", "18.000 bang"], "M")
P['q3_metro_pipe_timer'] = ("""#N canvas 0 0 400 300 10;
#X obj 10 10 loadbang;
#X obj 10 40 t b b;
#X obj 10 70 metro 5;
#X obj 10 100 t b b;
#X obj 100 130 timer;
#X obj 100 160 print T;
#X obj 10 130 f;
#X obj 50 160 + 1;
#X obj 10 190 pipe 2;
#X obj 10 220 print P;
#X connect 0 0 1 0;
#X connect 1 1 4 0;
#X connect 1 0 2 0;
#X connect 2 0 3 0;
#X connect 3 1 4 1;
#X connect 4 0 5 0;
#X connect 3 0 6 0;
#X connect 6 0 7 0;
#X connect 7 0 6 1;
#X connect 6 0 8 0;
#X connect 8 0 9 0;
""", None, None)
P['q4_line_ramp_stopped_on_tick'] = ("""#N canvas 0 0 400 300 10;
#X obj 10 10 loadbang;
#X obj 10 40 t b b;
#X msg 10 70 4 4;
#X obj 10 130 line 0 1;
#X obj 10 160 print L;
#X obj 100 70 del 2;
#X msg 100 100 stop;
#X connect 0 0 1 0;
#X connect 1 1 5 0;
#X connect 1 0 2 0;
#X connect 2 0 3 0;
#X connect 5 0 6 0;
#X connect 6 0 3 0;
#X connect 3 0 4 0;
""", ["0.000 0", "1.000 1"], "L")
for k, (pd, g, lab) in P.items():
    open(k + '.pd', 'w').write(pd)
    if g is not None:
        open(k + '.golden.txt', 'w').write(''.join(f"[@ {x.split()[0]}] {lab}: {x.split()[1]}\n" for x in g))
open('q3_metro_pipe_timer.golden.txt', 'w').write("""[@ 0.000] T: 0
[@ 2.000] P: 0
[@ 5.000] T: 5
[@ 7.000] P: 1
[@ 10.000] T: 10
[@ 12.000] P: 2
[@ 15.000] T: 15
[@ 17.000] P: 3
[@ 20.000] T: 20
""")
# q1 at 44.1 kHz: period (uint32)(3 * 44.1f) = 132, del 7 ms = 308 samples, then (uint32)(2 * 44.1f) = 88;
# ticks 0 132 264 | 396 (queued with the old period) 484 ... 1012; ms = (float)(1000.0 * ts / 44100), %.3f
ts = [0, 132, 264, 396, 484, 572, 660, 748, 836, 924, 1012]
ms = lambda x: '%.3f' % struct.unpack('<f', struct.pack('<f', 1000.0 * x / 44100))[0]
open('q1_metro_period_inlet_change.sr44100.golden.txt', 'w').write(
    ''.join(f"[@ {ms(t)}] q1: {i}\n" for i, t in enumerate(ts)))
# negative: q2's patch with a deliberately WRONG golden (an extra tick at 8 ms: the stop at 6 ms ignored)
open('n46_metro_stop_restart_wrong.pd', 'w').write(P['q2_metro_stop_restart_by_dels'][0])
open('n46_metro_stop_restart_wrong.golden.txt', 'w').write("""[@ 0.000] M: bang
[@ 4.000] M: bang
[@ 8.000] M: bang
[@ 10.000] M: bang
[@ 14.000] M: bang
[@ 18.000] M: bang
""")
