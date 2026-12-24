# The FascinationMachine patches I to V (`$PDLANG_FM_SRC`), read where they are and never copied here (the SOURCE
# argument, tests/README.md "Arguments"). <R> is the patch's numeral:
# - fm_<R>_1s: against vanilla Pd for the suite's length without host events. Pd posts on V's creation that it ignores
#   two signal connections into control inlets; pdlang ignores them without a post (trace-except).
# - fm_II_4s, fm_III_3s, fm_III_sr44100: the same for 4 s, for 3 s and at 44.1 kHz. III's FM depth is 0 for its first
#   second; II's binary32 `vd~` of pdlang mode first parts from Pd's after 2.1 s (deviations.tsv).
# - fm_<R>: against hvcc's own C, with its three parameters (Birds, Tweetiness and Intensity in V, Tempo, Transposition
#   and Intensity in the others) moved by patches/fm/fm_<R>.events over 400 blocks of 512 frames (350 in III), its
#   host-parameter descriptor too. III's wasm32 row is judged against hvcc's emcc build, which parts from its native
#   build after 1.8 s (WASM_GOLDEN).
# - fm_<R>_1s_hv: against hvcc's own C for the suite's length without host events, the reference of its -fmathowl row.
#
# The INEXACT arguments of fm_<R>_1s (the pd modes) and fm_<R>_1s_hv (hvcc mode, whose limits are its own) build each
# patch with -fprecision=single, -fmath=host and both, linked with the OWL map, each judged by `tol` against the row's
# own render (tests/README.md "Inexact builds"). The limits are those of tests/fixtures/inexact/patch-limits.tsv, whose
# header says how they are set (twice the error measured over 48000 frames) and why the SER is low. The SER of
# fm_I_1s's -fprecision=single build (78) and of fm_II_1s_hv (31) is set by the same rule over the suite's 48128 frames
# instead, because their last 128 frames hold most of the first's error and all of the second's.
SOURCE.fm_I_1s := PDLANG_FM_SRC/FascinationMachineI.pd
SOURCE.fm_II_1s := PDLANG_FM_SRC/FascinationMachineII.pd
SOURCE.fm_III_1s := PDLANG_FM_SRC/FascinationMachineIII.pd
SOURCE.fm_IV_1s := PDLANG_FM_SRC/FascinationMachineIV.pd
SOURCE.fm_V_1s := PDLANG_FM_SRC/FascinationMachineV.pd
SOURCE.fm_II_4s := PDLANG_FM_SRC/FascinationMachineII.pd
SOURCE.fm_III_3s := PDLANG_FM_SRC/FascinationMachineIII.pd
SOURCE.fm_III_sr44100 := PDLANG_FM_SRC/FascinationMachineIII.pd
SOURCE.fm_I := PDLANG_FM_SRC/FascinationMachineI.pd
SOURCE.fm_II := PDLANG_FM_SRC/FascinationMachineII.pd
SOURCE.fm_III := PDLANG_FM_SRC/FascinationMachineIII.pd
SOURCE.fm_IV := PDLANG_FM_SRC/FascinationMachineIV.pd
SOURCE.fm_V := PDLANG_FM_SRC/FascinationMachineV.pd
SOURCE.fm_I_1s_hv := PDLANG_FM_SRC/FascinationMachineI.pd
SOURCE.fm_II_1s_hv := PDLANG_FM_SRC/FascinationMachineII.pd
SOURCE.fm_III_1s_hv := PDLANG_FM_SRC/FascinationMachineIII.pd
SOURCE.fm_IV_1s_hv := PDLANG_FM_SRC/FascinationMachineIV.pd
SOURCE.fm_V_1s_hv := PDLANG_FM_SRC/FascinationMachineV.pd

WASM_GOLDEN.fm_III := 1

INEXACT.fm_I_1s := fprecision=single ch0:ser_min_db=78 ch0:spec_max_db=0.001 ch0:mag_min_db=102 ch1:ser_min_db=78 ch1:spec_max_db=0.001 ch1:mag_min_db=102 fmath=host ch0:ser_min_db=-7 ch0:spec_max_db=1.7 ch0:mag_min_db=-2 ch1:ser_min_db=-7 ch1:spec_max_db=1.7 ch1:mag_min_db=-2 fprecision=single+fmath=host ch0:ser_min_db=-7 ch0:spec_max_db=1.7 ch0:mag_min_db=-2 ch1:ser_min_db=-7 ch1:spec_max_db=1.7 ch1:mag_min_db=-2
INEXACT.fm_II_1s := fprecision=single ch0:ser_min_db=103 ch0:spec_max_db=0.001 ch0:mag_min_db=101 ch1:ser_min_db=103 ch1:spec_max_db=0.001 ch1:mag_min_db=101 fmath=host ch0:ser_min_db=40 ch0:spec_max_db=0.011 ch0:mag_min_db=37 ch1:ser_min_db=40 ch1:spec_max_db=0.011 ch1:mag_min_db=37 fprecision=single+fmath=host ch0:ser_min_db=40 ch0:spec_max_db=0.011 ch0:mag_min_db=37 ch1:ser_min_db=40 ch1:spec_max_db=0.011 ch1:mag_min_db=37
INEXACT.fm_III_1s := fprecision=single ch0:ser_min_db=106 ch0:spec_max_db=0.001 ch0:mag_min_db=94 ch1:ser_min_db=106 ch1:spec_max_db=0.001 ch1:mag_min_db=94 fmath=host ch0:ser_min_db=50 ch0:spec_max_db=0.001 ch0:mag_min_db=38 ch1:ser_min_db=50 ch1:spec_max_db=0.001 ch1:mag_min_db=38 fprecision=single+fmath=host ch0:ser_min_db=50 ch0:spec_max_db=0.001 ch0:mag_min_db=38 ch1:ser_min_db=50 ch1:spec_max_db=0.001 ch1:mag_min_db=38
INEXACT.fm_IV_1s := fprecision=single ch0:ser_min_db=97 ch0:spec_max_db=0.001 ch0:mag_min_db=94 ch1:ser_min_db=97 ch1:spec_max_db=0.001 ch1:mag_min_db=94 fmath=host ch0:ser_min_db=33 ch0:spec_max_db=0.044 ch0:mag_min_db=31 ch1:ser_min_db=33 ch1:spec_max_db=0.044 ch1:mag_min_db=31 fprecision=single+fmath=host ch0:ser_min_db=33 ch0:spec_max_db=0.044 ch0:mag_min_db=31 ch1:ser_min_db=33 ch1:spec_max_db=0.044 ch1:mag_min_db=31
INEXACT.fm_V_1s := fprecision=single ch0:ser_min_db=122 ch0:max_cents=2.9e-05 ch0:spec_max_db=0.001 ch0:mag_min_db=113 ch1:ser_min_db=122 ch1:max_cents=2.9e-05 ch1:spec_max_db=0.001 ch1:mag_min_db=113 fmath=host ch0:ser_min_db=86 ch0:max_cents=0.0021 ch0:spec_max_db=0.001 ch0:mag_min_db=75 ch1:ser_min_db=86 ch1:max_cents=0.0021 ch1:spec_max_db=0.001 ch1:mag_min_db=75 fprecision=single+fmath=host ch0:ser_min_db=86 ch0:max_cents=0.002 ch0:spec_max_db=0.001 ch0:mag_min_db=75 ch1:ser_min_db=86 ch1:max_cents=0.002 ch1:spec_max_db=0.001 ch1:mag_min_db=75
INEXACT.fm_I_1s_hv := fmath=host ch0:ser_min_db=5 ch0:spec_max_db=4.5 ch0:mag_min_db=10 ch1:ser_min_db=5 ch1:spec_max_db=4.5 ch1:mag_min_db=10
INEXACT.fm_II_1s_hv := fmath=host ch0:ser_min_db=31 ch0:spec_max_db=0.001 ch0:mag_min_db=200 ch1:ser_min_db=31 ch1:spec_max_db=0.001 ch1:mag_min_db=200
INEXACT.fm_III_1s_hv := fmath=host ch0:ser_min_db=36 ch0:spec_max_db=0.0041 ch0:mag_min_db=24 ch1:ser_min_db=36 ch1:spec_max_db=0.0041 ch1:mag_min_db=24
INEXACT.fm_IV_1s_hv := fmath=host ch0:ser_min_db=25 ch0:spec_max_db=0.018 ch0:mag_min_db=29 ch1:ser_min_db=25 ch1:spec_max_db=0.018 ch1:mag_min_db=29
INEXACT.fm_V_1s_hv := fmath=host ch0:ser_min_db=8 ch0:max_cents=23 ch0:spec_max_db=2.6 ch0:mag_min_db=-6 ch1:ser_min_db=8 ch1:max_cents=23 ch1:spec_max_db=2.6 ch1:mag_min_db=-6

fm_I_1s-libpd fm_I_1s-pdlang: golden/libpd/fm_I_1s.out
	exact $@ $^
	trace $@ $^

fm_II_1s-libpd fm_II_1s-pdlang: golden/libpd/fm_II_1s.out
	exact $@ $^
	trace $@ $^

fm_III_1s-libpd fm_III_1s-pdlang: golden/libpd/fm_III_1s.out
	exact $@ $^
	trace $@ $^

fm_IV_1s-libpd fm_IV_1s-pdlang: golden/libpd/fm_IV_1s.out
	exact $@ $^
	trace $@ $^

fm_V_1s-libpd fm_V_1s-pdlang: golden/libpd/fm_V_1s.out
	exact $@ $^
	trace-except $@ $^ 'audio signal outlet connected to nonsignal inlet \(ignored\)$$'

fm_II_4s-libpd: golden/libpd-f192000/fm_II_4s.out
	exact $@ $^
	trace $@ $^

fm_II_4s-pdlang: golden/libpd-f192000/fm_II_4s.out
	snr $@ $^ 194.12
	trace $@ $^

fm_III_3s-libpd fm_III_3s-pdlang: golden/libpd-f144000/fm_III_3s.out
	exact $@ $^
	trace $@ $^

fm_III_sr44100-libpd fm_III_sr44100-pdlang: golden/libpd-sr44100/fm_III_sr44100.out
	exact $@ $^
	trace $@ $^

fm_I-hvcc: golden/hvcc-f204800-info/fm_I.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

fm_II-hvcc: golden/hvcc-f204800-info/fm_II.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

fm_III-hvcc: golden/hvcc-f179200-info/fm_III.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

fm_IV-hvcc: golden/hvcc-f204800-info/fm_IV.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

fm_V-hvcc: golden/hvcc-f204800-info/fm_V.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

fm_I_1s_hv-hvcc: golden/hvcc/fm_I_1s_hv.out
	exact $@ $^
	trace $@ $^

fm_II_1s_hv-hvcc: golden/hvcc/fm_II_1s_hv.out
	exact $@ $^
	trace $@ $^

fm_III_1s_hv-hvcc: golden/hvcc/fm_III_1s_hv.out
	exact $@ $^
	trace $@ $^

fm_IV_1s_hv-hvcc: golden/hvcc/fm_IV_1s_hv.out
	exact $@ $^
	trace $@ $^

fm_V_1s_hv-hvcc: golden/hvcc/fm_V_1s_hv.out
	exact $@ $^
	trace $@ $^
