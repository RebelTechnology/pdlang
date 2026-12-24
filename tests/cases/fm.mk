# The FascinationMachine patches (`$PDLANG_FM_SRC`), read where they are and never copied here (the SOURCE argument,
# tests/README.md "Arguments"): FascinationMachine I against vanilla Pd without host events (fm_I_1s), and
# against hvcc's own C over 400 blocks of 512 frames with its three parameters, Tempo, Transposition and Intensity, moved
# at the blocks 0, 90, 160, 220 and 310 (fm_I, patches/fm/fm_I.events), its host-parameter descriptor too.
# FascinationMachine III against vanilla Pd for 3 s, and at 44.1 kHz.
SOURCE.fm_I_1s := PDLANG_FM_SRC/FascinationMachineI.pd
SOURCE.fm_I := PDLANG_FM_SRC/FascinationMachineI.pd
SOURCE.fm_III_3s := PDLANG_FM_SRC/FascinationMachineIII.pd
SOURCE.fm_III_sr44100 := PDLANG_FM_SRC/FascinationMachineIII.pd

fm_I_1s-libpd fm_I_1s-pdlang: golden/libpd/fm_I_1s.out
	exact $@ $^
	trace $@ $^

fm_I-hvcc: golden/hvcc-f204800-info/fm_I.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

fm_III_3s-libpd fm_III_3s-pdlang: golden/libpd-f144000/fm_III_3s.out
	exact $@ $^
	trace $@ $^

fm_III_sr44100-libpd fm_III_sr44100-pdlang: golden/libpd-sr44100/fm_III_sr44100.out
	exact $@ $^
	trace $@ $^
