# The OWL patch library (`$PDLANG_PLIB_SRC`): the 61 patches of tests/tools/plib/gate-patches.txt, whole instruments and
# effects by many authors, read where they are and never copied here, as their licences are unstated (the SOURCE
# argument, tests/README.md "Arguments"). A patch is named after its folder in the library.
#
# Each has two names. plib_<name> is judged against vanilla Pd in both pd modes (HOST_SEND: its sends of the names it
# exposes to the host, in the trace). plib_<name>_hv is judged against hvcc's own C, its host sends
# (golden/hvcc-sends-info/) and host-parameter descriptor too, and also runs on wasm32 and links for thumbv7em. The
# two differ in their events: hvcc's oracle takes a name only when hvcc lists it as a parameter, so the _hv events
# name every other receive by its hvcc hash (`msg 0x<hash> f:<value>`), which Pd's oracle refuses.
#
# The rows against Pd get no MIDI input: an event has no form that reaches both Pd's notein and pdlang's. Six patches
# play from it, and only their _hv rows hear it (`list 0x<hash> ...` to __hv_notein, or __hv_ctlin for
# _Lich_Polysequencer). Without it plib_FmDroneDelay and plib_FmDronePoly are silent in Pd, so their `exact` compares
# zeros and does not reach their vd~; plib_FmPerc and plib_Kick_Drum sound without it.
# plib_MagusCVTrigger and plib__Lich_Polysequencer have no sound with it either.
#
# The events (patches/plib/) are the stimulus tests/tools/plib/plib_report.py derives from hvcc's IR of the patch: four
# phases of 12288 frames, in each of which every knob takes another quarter of its range and every button is pressed
# and released. A patch with an adc~ hears tests/input.h's channels, as in every row.
#
# hvcc mode is `exact` on every patch. plib_5_oscillator_hv: hvcc's emcc build parts from its native build, so the
# wasm32 row is judged against the emcc build (WASM_GOLDEN). The pd modes are `exact` but for the `snr` rows and the
# two `trace-except` patches (Pd posts to its console, pdlang does not); deviations.tsv has each one's measure and cause.

WASM_GOLDEN.plib_5_oscillator_hv := 1
SOURCE.plib_5_oscillator := PDLANG_PLIB_SRC/5_oscillator/multisaw75.pd
SOURCE.plib_5_oscillator_hv := PDLANG_PLIB_SRC/5_oscillator/multisaw75.pd
SOURCE.plib_4_saw := PDLANG_PLIB_SRC/4_saw/owl_hypersaw.pd
SOURCE.plib_4_saw_hv := PDLANG_PLIB_SRC/4_saw/owl_hypersaw.pd
SOURCE.plib_Fascination_I := PDLANG_PLIB_SRC/Fascination_I/_main_pluckstringfm.pd
SOURCE.plib_Fascination_I_hv := PDLANG_PLIB_SRC/Fascination_I/_main_pluckstringfm.pd
SOURCE.plib_Fascination_III := PDLANG_PLIB_SRC/Fascination_III/_main_SpaceDrone.pd
SOURCE.plib_Fascination_III_hv := PDLANG_PLIB_SRC/Fascination_III/_main_SpaceDrone.pd
SOURCE.plib_Fascination_IV := PDLANG_PLIB_SRC/Fascination_IV/_main_chord_fasci4.pd
SOURCE.plib_Fascination_IV_hv := PDLANG_PLIB_SRC/Fascination_IV/_main_chord_fasci4.pd
SOURCE.plib_Wavefolder := PDLANG_PLIB_SRC/Wavefolder/wavefolder13.pd
SOURCE.plib_Wavefolder_hv := PDLANG_PLIB_SRC/Wavefolder/wavefolder13.pd
SOURCE.plib_Fascination_V := PDLANG_PLIB_SRC/Fascination_V/main_nature3.pd
SOURCE.plib_Fascination_V_hv := PDLANG_PLIB_SRC/Fascination_V/main_nature3.pd
SOURCE.plib__Lich_Dual_sample_and_hold := PDLANG_PLIB_SRC/_Lich_Dual_sample_and_hold/LICH_dual_sample_and_hold.pd
HOST_SEND.plib__Lich_Dual_sample_and_hold := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib__Lich_Dual_sample_and_hold_hv := PDLANG_PLIB_SRC/_Lich_Dual_sample_and_hold/LICH_dual_sample_and_hold.pd
SOURCE.plib_Liches_Brew_v1 := PDLANG_PLIB_SRC/Liches_Brew_v1/Liches_Brew_v1.pd
HOST_SEND.plib_Liches_Brew_v1 := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_Liches_Brew_v1_hv := PDLANG_PLIB_SRC/Liches_Brew_v1/Liches_Brew_v1.pd
SOURCE.plib_PD_Sine_Wave_Tutorial := PDLANG_PLIB_SRC/PD_Sine_Wave_Tutorial/Tutorial_1-SineWaves.pd
SOURCE.plib_PD_Sine_Wave_Tutorial_hv := PDLANG_PLIB_SRC/PD_Sine_Wave_Tutorial/Tutorial_1-SineWaves.pd
SOURCE.plib_grstlzr := PDLANG_PLIB_SRC/grstlzr/gristelizer_simp.pd
SOURCE.plib_grstlzr_hv := PDLANG_PLIB_SRC/grstlzr/gristelizer_simp.pd
SOURCE.plib_addi_seq := PDLANG_PLIB_SRC/addi_seq/addi-seq.pd
HOST_SEND.plib_addi_seq := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_addi_seq_hv := PDLANG_PLIB_SRC/addi_seq/addi-seq.pd
SOURCE.plib_PdSineOscTest := PDLANG_PLIB_SRC/PdSineOscTest/sineosctest.pd
HOST_SEND.plib_PdSineOscTest := Send1,Send2
SOURCE.plib_PdSineOscTest_hv := PDLANG_PLIB_SRC/PdSineOscTest/sineosctest.pd
SOURCE.plib_Jet_Engine := PDLANG_PLIB_SRC/Jet_Engine/jetengine1.pd
SOURCE.plib_Jet_Engine_hv := PDLANG_PLIB_SRC/Jet_Engine/jetengine1.pd
SOURCE.plib_improved_PD_template := PDLANG_PLIB_SRC/improved_PD_template/pd_template.pd
SOURCE.plib_improved_PD_template_hv := PDLANG_PLIB_SRC/improved_PD_template/pd_template.pd
SOURCE.plib__Lich_tuplet_trigger_sequencer := PDLANG_PLIB_SRC/_Lich_tuplet_trigger_sequencer/Befaco_Lich_Tuplet_drumsynth_2g1.pd
HOST_SEND.plib__Lich_tuplet_trigger_sequencer := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib__Lich_tuplet_trigger_sequencer_hv := PDLANG_PLIB_SRC/_Lich_tuplet_trigger_sequencer/Befaco_Lich_Tuplet_drumsynth_2g1.pd
SOURCE.plib_Lich_DMTF := PDLANG_PLIB_SRC/Lich_DMTF/my_dmtf.pd
HOST_SEND.plib_Lich_DMTF := BUTTON_A,BUTTON_B,CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_Lich_DMTF_hv := PDLANG_PLIB_SRC/Lich_DMTF/my_dmtf.pd
SOURCE.plib_Roto := PDLANG_PLIB_SRC/Roto/rotary6b.pd
SOURCE.plib_Roto_hv := PDLANG_PLIB_SRC/Roto/rotary6b.pd
SOURCE.plib_Flanjoe := PDLANG_PLIB_SRC/Flanjoe/_main.pd
SOURCE.plib_Flanjoe_hv := PDLANG_PLIB_SRC/Flanjoe/_main.pd
SOURCE.plib_Gate_Logic_NOR_Lich_ := PDLANG_PLIB_SRC/Gate_Logic_NOR_Lich_/GATE_LOGIC_NOR_v2.pd
HOST_SEND.plib_Gate_Logic_NOR_Lich_ := GATE_OUT
SOURCE.plib_Gate_Logic_NOR_Lich__hv := PDLANG_PLIB_SRC/Gate_Logic_NOR_Lich_/GATE_LOGIC_NOR_v2.pd
SOURCE.plib_Gate_Logic_XOR_Lich_ := PDLANG_PLIB_SRC/Gate_Logic_XOR_Lich_/GATE_LOGIC_XOR_v2.pd
HOST_SEND.plib_Gate_Logic_XOR_Lich_ := GATE_OUT
SOURCE.plib_Gate_Logic_XOR_Lich__hv := PDLANG_PLIB_SRC/Gate_Logic_XOR_Lich_/GATE_LOGIC_XOR_v2.pd
SOURCE.plib_Gate_Logic_AND_Lich_ := PDLANG_PLIB_SRC/Gate_Logic_AND_Lich_/GATE_LOGIC_AND_v2.pd
HOST_SEND.plib_Gate_Logic_AND_Lich_ := GATE_OUT
SOURCE.plib_Gate_Logic_AND_Lich__hv := PDLANG_PLIB_SRC/Gate_Logic_AND_Lich_/GATE_LOGIC_AND_v2.pd
SOURCE.plib_Gate_Logic_OR_Lich_ := PDLANG_PLIB_SRC/Gate_Logic_OR_Lich_/GATE_LOGIC_OR_v2.pd
HOST_SEND.plib_Gate_Logic_OR_Lich_ := GATE_OUT
SOURCE.plib_Gate_Logic_OR_Lich__hv := PDLANG_PLIB_SRC/Gate_Logic_OR_Lich_/GATE_LOGIC_OR_v2.pd
SOURCE.plib__LICH_ADSR_envelope := PDLANG_PLIB_SRC/_LICH_ADSR_envelope/lich_adsr.pd
HOST_SEND.plib__LICH_ADSR_envelope := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib__LICH_ADSR_envelope_hv := PDLANG_PLIB_SRC/_LICH_ADSR_envelope/lich_adsr.pd
SOURCE.plib_Gate_Logic_NAND_Lich_ := PDLANG_PLIB_SRC/Gate_Logic_NAND_Lich_/GATE_LOGIC_NAND_v2.pd
HOST_SEND.plib_Gate_Logic_NAND_Lich_ := GATE_OUT
SOURCE.plib_Gate_Logic_NAND_Lich__hv := PDLANG_PLIB_SRC/Gate_Logic_NAND_Lich_/GATE_LOGIC_NAND_v2.pd
SOURCE.plib_Gate_Logic_XNOR_Lich_ := PDLANG_PLIB_SRC/Gate_Logic_XNOR_Lich_/GATE_LOGIC_XNOR_v2.pd
HOST_SEND.plib_Gate_Logic_XNOR_Lich_ := GATE_OUT
SOURCE.plib_Gate_Logic_XNOR_Lich__hv := PDLANG_PLIB_SRC/Gate_Logic_XNOR_Lich_/GATE_LOGIC_XNOR_v2.pd
SOURCE.plib__LICH_VCA_and_LFO_vibratto := PDLANG_PLIB_SRC/_LICH_VCA_and_LFO_vibratto/volume.pd
HOST_SEND.plib__LICH_VCA_and_LFO_vibratto := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib__LICH_VCA_and_LFO_vibratto_hv := PDLANG_PLIB_SRC/_LICH_VCA_and_LFO_vibratto/volume.pd
SOURCE.plib_MagusCVTrigger := PDLANG_PLIB_SRC/MagusCVTrigger/Cactus_Trigger_Version_3_AA.pd
HOST_SEND.plib_MagusCVTrigger := trigger1,trigger2,trigger3,trigger4,trigger5,trigger6,trigger7,trigger8
SOURCE.plib_MagusCVTrigger_hv := PDLANG_PLIB_SRC/MagusCVTrigger/Cactus_Trigger_Version_3_AA.pd
SOURCE.plib_ACID_Groovebox := PDLANG_PLIB_SRC/ACID_Groovebox/acidmachine-osm.pd
SOURCE.plib_ACID_Groovebox_hv := PDLANG_PLIB_SRC/ACID_Groovebox/acidmachine-osm.pd
SOURCE.plib_PhaseClocks := PDLANG_PLIB_SRC/PhaseClocks/Phaseclock2.pd
HOST_SEND.plib_PhaseClocks := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_PhaseClocks_hv := PDLANG_PLIB_SRC/PhaseClocks/Phaseclock2.pd
SOURCE.plib_messydelay := PDLANG_PLIB_SRC/messydelay/pingeddelay_r.pd
SOURCE.plib_messydelay_hv := PDLANG_PLIB_SRC/messydelay/pingeddelay_r.pd
SOURCE.plib_Cloud_Delay := PDLANG_PLIB_SRC/Cloud_Delay/cloud_delay.pd
SOURCE.plib_Cloud_Delay_hv := PDLANG_PLIB_SRC/Cloud_Delay/cloud_delay.pd
SOURCE.plib_PD_Phaser := PDLANG_PLIB_SRC/PD_Phaser/phaser_clipped6a.pd
SOURCE.plib_PD_Phaser_hv := PDLANG_PLIB_SRC/PD_Phaser/phaser_clipped6a.pd
SOURCE.plib__LICH_2LFO_GATER := PDLANG_PLIB_SRC/_LICH_2LFO_GATER/LFO-09_240120.pd
HOST_SEND.plib__LICH_2LFO_GATER := CV_OUT_1,CV_OUT_2
SOURCE.plib__LICH_2LFO_GATER_hv := PDLANG_PLIB_SRC/_LICH_2LFO_GATER/LFO-09_240120.pd
SOURCE.plib__LICH_Margot_Chorus := PDLANG_PLIB_SRC/_LICH_Margot_Chorus/Lich_Margot_Chorus_1.1.pd
HOST_SEND.plib__LICH_Margot_Chorus := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib__LICH_Margot_Chorus_hv := PDLANG_PLIB_SRC/_LICH_Margot_Chorus/Lich_Margot_Chorus_1.1.pd
SOURCE.plib_FlynnsFrontier := PDLANG_PLIB_SRC/FlynnsFrontier/Flynns_Frontier_version2.pd
HOST_SEND.plib_FlynnsFrontier := BUTTON_B,CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_FlynnsFrontier_hv := PDLANG_PLIB_SRC/FlynnsFrontier/Flynns_Frontier_version2.pd
SOURCE.plib_Granular_Delay := PDLANG_PLIB_SRC/Granular_Delay/owl_granulardelay_working.pd
SOURCE.plib_Granular_Delay_hv := PDLANG_PLIB_SRC/Granular_Delay/owl_granulardelay_working.pd
SOURCE.plib_sawcv8stamp := PDLANG_PLIB_SRC/sawcv8stamp/sawcv8StAmp.pd
SOURCE.plib_sawcv8stamp_hv := PDLANG_PLIB_SRC/sawcv8stamp/sawcv8StAmp.pd
SOURCE.plib_sawcvstnoamp := PDLANG_PLIB_SRC/sawcvstnoamp/sawcv8st.pd
SOURCE.plib_sawcvstnoamp_hv := PDLANG_PLIB_SRC/sawcvstnoamp/sawcv8st.pd
SOURCE.plib_Filtremolo := PDLANG_PLIB_SRC/Filtremolo/Filtremolo.pd
SOURCE.plib_Filtremolo_hv := PDLANG_PLIB_SRC/Filtremolo/Filtremolo.pd
SOURCE.plib_FmPerc := PDLANG_PLIB_SRC/FmPerc/fmperc.pd
SOURCE.plib_FmPerc_hv := PDLANG_PLIB_SRC/FmPerc/fmperc.pd
SOURCE.plib_Kick_Drum := PDLANG_PLIB_SRC/Kick_Drum/Kick.pd
SOURCE.plib_Kick_Drum_hv := PDLANG_PLIB_SRC/Kick_Drum/Kick.pd
SOURCE.plib_FmDroneDelay := PDLANG_PLIB_SRC/FmDroneDelay/fmdronedelay3.pd
SOURCE.plib_FmDroneDelay_hv := PDLANG_PLIB_SRC/FmDroneDelay/fmdronedelay3.pd
SOURCE.plib_Encrypter := PDLANG_PLIB_SRC/Encrypter/jrp-encrypter.pd
SOURCE.plib_Encrypter_hv := PDLANG_PLIB_SRC/Encrypter/jrp-encrypter.pd
SOURCE.plib_Harmonic_Sweep := PDLANG_PLIB_SRC/Harmonic_Sweep/jrp-harm-reso.pd
SOURCE.plib_Harmonic_Sweep_hv := PDLANG_PLIB_SRC/Harmonic_Sweep/jrp-harm-reso.pd
SOURCE.plib_Desktop_Sampler := PDLANG_PLIB_SRC/Desktop_Sampler/sampletest.pd
SOURCE.plib_Desktop_Sampler_hv := PDLANG_PLIB_SRC/Desktop_Sampler/sampletest.pd
SOURCE.plib_PD_Sampler_Looper_tutorial := PDLANG_PLIB_SRC/PD_Sampler_Looper_tutorial/Tutorial_2-SamplerLooper.pd
SOURCE.plib_PD_Sampler_Looper_tutorial_hv := PDLANG_PLIB_SRC/PD_Sampler_Looper_tutorial/Tutorial_2-SamplerLooper.pd
SOURCE.plib_MonoLooper := PDLANG_PLIB_SRC/MonoLooper/Looper2.pd
SOURCE.plib_MonoLooper_hv := PDLANG_PLIB_SRC/MonoLooper/Looper2.pd
SOURCE.plib_GlitchyMonoLooper := PDLANG_PLIB_SRC/GlitchyMonoLooper/simpleSampler3.pd
SOURCE.plib_GlitchyMonoLooper_hv := PDLANG_PLIB_SRC/GlitchyMonoLooper/simpleSampler3.pd
SOURCE.plib_Quad_LFO := PDLANG_PLIB_SRC/Quad_LFO/lfo-lich.pd
HOST_SEND.plib_Quad_LFO := CV_OUT_1,CV_OUT_2
SOURCE.plib_Quad_LFO_hv := PDLANG_PLIB_SRC/Quad_LFO/lfo-lich.pd
SOURCE.plib_EggBeater := PDLANG_PLIB_SRC/EggBeater/grindy-lich.pd
SOURCE.plib_EggBeater_hv := PDLANG_PLIB_SRC/EggBeater/grindy-lich.pd
SOURCE.plib_quadsine := PDLANG_PLIB_SRC/quadsine/quadsine.pd
SOURCE.plib_quadsine_hv := PDLANG_PLIB_SRC/quadsine/quadsine.pd
SOURCE.plib_Fascination_II := PDLANG_PLIB_SRC/Fascination_II/_main_bongos_synth3.pd
SOURCE.plib_Fascination_II_hv := PDLANG_PLIB_SRC/Fascination_II/_main_bongos_synth3.pd
SOURCE.plib_TralfamadorianDelay := PDLANG_PLIB_SRC/TralfamadorianDelay/T4DLTD_v101.pd
HOST_SEND.plib_TralfamadorianDelay := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_TralfamadorianDelay_hv := PDLANG_PLIB_SRC/TralfamadorianDelay/T4DLTD_v101.pd
SOURCE.plib_gamAray := PDLANG_PLIB_SRC/gamAray/gamAray.pd
HOST_SEND.plib_gamAray := BUTTON_A,BUTTON_B,CV_OUT_1,CV_OUT_2
SOURCE.plib_gamAray_hv := PDLANG_PLIB_SRC/gamAray/gamAray.pd
SOURCE.plib_modulAtron := PDLANG_PLIB_SRC/modulAtron/modulAtron.pd
HOST_SEND.plib_modulAtron := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_modulAtron_hv := PDLANG_PLIB_SRC/modulAtron/modulAtron.pd
SOURCE.plib_Pluck := PDLANG_PLIB_SRC/Pluck/Lich_PD_pluck.pd
HOST_SEND.plib_Pluck := CV_OUT_1,CV_OUT_2,GATE_OUT
SOURCE.plib_Pluck_hv := PDLANG_PLIB_SRC/Pluck/Lich_PD_pluck.pd
SOURCE.plib_FmDronePoly := PDLANG_PLIB_SRC/FmDronePoly/Fmdronepoly.pd
SOURCE.plib_FmDronePoly_hv := PDLANG_PLIB_SRC/FmDronePoly/Fmdronepoly.pd
SOURCE.plib__Lich_Polysequencer := PDLANG_PLIB_SRC/_Lich_Polysequencer/PolySequer.pd
HOST_SEND.plib__Lich_Polysequencer := BUTTON_B,CV_OUT_1,CV_OUT_2,ClockLed,GATE_OUT
SOURCE.plib__Lich_Polysequencer_hv := PDLANG_PLIB_SRC/_Lich_Polysequencer/PolySequer.pd
SOURCE.plib_Karl_bird_generator := PDLANG_PLIB_SRC/Karl_bird_generator/laserdave-karl.pd
SOURCE.plib_Karl_bird_generator_hv := PDLANG_PLIB_SRC/Karl_bird_generator/laserdave-karl.pd
SOURCE.plib__Lich_Randelope := PDLANG_PLIB_SRC/_Lich_Randelope/Randelope.pd
HOST_SEND.plib__Lich_Randelope := BUTTON_B,BurstOut,CV_OUT_1,CV_OUT_2
SOURCE.plib__Lich_Randelope_hv := PDLANG_PLIB_SRC/_Lich_Randelope/Randelope.pd

plib_5_oscillator-libpd plib_5_oscillator-pdlang: golden/libpd/plib_5_oscillator.out
	exact $@ $^
	trace $@ $^

plib_5_oscillator_hv-hvcc: golden/hvcc-info/plib_5_oscillator_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_4_saw-libpd plib_4_saw-pdlang: golden/libpd/plib_4_saw.out
	exact $@ $^
	trace $@ $^

plib_4_saw_hv-hvcc: golden/hvcc-info/plib_4_saw_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Fascination_I-libpd: golden/libpd/plib_Fascination_I.out
	exact $@ $^
	trace $@ $^

plib_Fascination_I-pdlang: golden/libpd/plib_Fascination_I.out
	snr $@ $^ 175.06
	trace $@ $^

plib_Fascination_I_hv-hvcc: golden/hvcc-info/plib_Fascination_I_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Fascination_III-libpd: golden/libpd/plib_Fascination_III.out
	exact $@ $^
	trace $@ $^

plib_Fascination_III-pdlang: golden/libpd/plib_Fascination_III.out
	snr $@ $^ 168.77
	trace $@ $^

plib_Fascination_III_hv-hvcc: golden/hvcc-info/plib_Fascination_III_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Fascination_IV-libpd plib_Fascination_IV-pdlang: golden/libpd/plib_Fascination_IV.out
	exact $@ $^
	trace $@ $^

plib_Fascination_IV_hv-hvcc: golden/hvcc-info/plib_Fascination_IV_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Wavefolder-libpd plib_Wavefolder-pdlang: golden/libpd/plib_Wavefolder.out
	exact $@ $^
	trace $@ $^

plib_Wavefolder_hv-hvcc: golden/hvcc-info/plib_Wavefolder_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Fascination_V-libpd plib_Fascination_V-pdlang: golden/libpd/plib_Fascination_V.out
	exact $@ $^
	trace-except $@ $^ 'audio signal outlet connected to nonsignal inlet'

plib_Fascination_V_hv-hvcc: golden/hvcc-info/plib_Fascination_V_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__Lich_Dual_sample_and_hold-libpd plib__Lich_Dual_sample_and_hold-pdlang: golden/libpd/plib__Lich_Dual_sample_and_hold.out
	exact $@ $^
	trace $@ $^

plib__Lich_Dual_sample_and_hold_hv-hvcc: golden/hvcc-sends-info/plib__Lich_Dual_sample_and_hold_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Liches_Brew_v1-libpd plib_Liches_Brew_v1-pdlang: golden/libpd/plib_Liches_Brew_v1.out
	exact $@ $^
	trace $@ $^

plib_Liches_Brew_v1_hv-hvcc: golden/hvcc-sends-info/plib_Liches_Brew_v1_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_PD_Sine_Wave_Tutorial-libpd plib_PD_Sine_Wave_Tutorial-pdlang: golden/libpd/plib_PD_Sine_Wave_Tutorial.out
	exact $@ $^
	trace $@ $^

plib_PD_Sine_Wave_Tutorial_hv-hvcc: golden/hvcc-info/plib_PD_Sine_Wave_Tutorial_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_grstlzr-libpd plib_grstlzr-pdlang: golden/libpd/plib_grstlzr.out
	exact $@ $^
	trace $@ $^

plib_grstlzr_hv-hvcc: golden/hvcc-info/plib_grstlzr_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_addi_seq-libpd plib_addi_seq-pdlang: golden/libpd/plib_addi_seq.out
	exact $@ $^
	trace $@ $^

plib_addi_seq_hv-hvcc: golden/hvcc-sends-info/plib_addi_seq_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_PdSineOscTest-libpd plib_PdSineOscTest-pdlang: golden/libpd/plib_PdSineOscTest.out
	snr $@ $^ 146.86
	trace $@ $^

plib_PdSineOscTest_hv-hvcc: golden/hvcc-sends-info/plib_PdSineOscTest_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Jet_Engine-libpd plib_Jet_Engine-pdlang: golden/libpd/plib_Jet_Engine.out
	exact $@ $^
	trace $@ $^

plib_Jet_Engine_hv-hvcc: golden/hvcc-info/plib_Jet_Engine_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_improved_PD_template-libpd plib_improved_PD_template-pdlang: golden/libpd/plib_improved_PD_template.out
	exact $@ $^
	trace $@ $^

plib_improved_PD_template_hv-hvcc: golden/hvcc-info/plib_improved_PD_template_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__Lich_tuplet_trigger_sequencer-libpd plib__Lich_tuplet_trigger_sequencer-pdlang: golden/libpd/plib__Lich_tuplet_trigger_sequencer.out
	exact $@ $^
	trace $@ $^

plib__Lich_tuplet_trigger_sequencer_hv-hvcc: golden/hvcc-sends-info/plib__Lich_tuplet_trigger_sequencer_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Lich_DMTF-libpd plib_Lich_DMTF-pdlang: golden/libpd/plib_Lich_DMTF.out
	exact $@ $^
	trace $@ $^

plib_Lich_DMTF_hv-hvcc: golden/hvcc-sends-info/plib_Lich_DMTF_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Roto-libpd plib_Roto-pdlang: golden/libpd/plib_Roto.out
	exact $@ $^
	trace $@ $^

plib_Roto_hv-hvcc: golden/hvcc-info/plib_Roto_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Flanjoe-libpd: golden/libpd/plib_Flanjoe.out
	exact $@ $^
	trace $@ $^

plib_Flanjoe-pdlang: golden/libpd/plib_Flanjoe.out
	snr $@ $^ 141.04
	trace $@ $^

plib_Flanjoe_hv-hvcc: golden/hvcc-info/plib_Flanjoe_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Gate_Logic_NOR_Lich_-libpd plib_Gate_Logic_NOR_Lich_-pdlang: golden/libpd/plib_Gate_Logic_NOR_Lich_.out
	exact $@ $^
	trace $@ $^

plib_Gate_Logic_NOR_Lich__hv-hvcc: golden/hvcc-sends-info/plib_Gate_Logic_NOR_Lich__hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Gate_Logic_XOR_Lich_-libpd plib_Gate_Logic_XOR_Lich_-pdlang: golden/libpd/plib_Gate_Logic_XOR_Lich_.out
	exact $@ $^
	trace $@ $^

plib_Gate_Logic_XOR_Lich__hv-hvcc: golden/hvcc-sends-info/plib_Gate_Logic_XOR_Lich__hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Gate_Logic_AND_Lich_-libpd plib_Gate_Logic_AND_Lich_-pdlang: golden/libpd/plib_Gate_Logic_AND_Lich_.out
	exact $@ $^
	trace $@ $^

plib_Gate_Logic_AND_Lich__hv-hvcc: golden/hvcc-sends-info/plib_Gate_Logic_AND_Lich__hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Gate_Logic_OR_Lich_-libpd plib_Gate_Logic_OR_Lich_-pdlang: golden/libpd/plib_Gate_Logic_OR_Lich_.out
	exact $@ $^
	trace $@ $^

plib_Gate_Logic_OR_Lich__hv-hvcc: golden/hvcc-sends-info/plib_Gate_Logic_OR_Lich__hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__LICH_ADSR_envelope-libpd plib__LICH_ADSR_envelope-pdlang: golden/libpd/plib__LICH_ADSR_envelope.out
	exact $@ $^
	trace $@ $^

plib__LICH_ADSR_envelope_hv-hvcc: golden/hvcc-sends-info/plib__LICH_ADSR_envelope_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Gate_Logic_NAND_Lich_-libpd plib_Gate_Logic_NAND_Lich_-pdlang: golden/libpd/plib_Gate_Logic_NAND_Lich_.out
	exact $@ $^
	trace $@ $^

plib_Gate_Logic_NAND_Lich__hv-hvcc: golden/hvcc-sends-info/plib_Gate_Logic_NAND_Lich__hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Gate_Logic_XNOR_Lich_-libpd plib_Gate_Logic_XNOR_Lich_-pdlang: golden/libpd/plib_Gate_Logic_XNOR_Lich_.out
	exact $@ $^
	trace $@ $^

plib_Gate_Logic_XNOR_Lich__hv-hvcc: golden/hvcc-sends-info/plib_Gate_Logic_XNOR_Lich__hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__LICH_VCA_and_LFO_vibratto-libpd plib__LICH_VCA_and_LFO_vibratto-pdlang: golden/libpd/plib__LICH_VCA_and_LFO_vibratto.out
	exact $@ $^
	trace $@ $^

plib__LICH_VCA_and_LFO_vibratto_hv-hvcc: golden/hvcc-sends-info/plib__LICH_VCA_and_LFO_vibratto_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_MagusCVTrigger-libpd plib_MagusCVTrigger-pdlang: golden/libpd/plib_MagusCVTrigger.out
	exact $@ $^
	trace $@ $^

plib_MagusCVTrigger_hv-hvcc: golden/hvcc-sends-info/plib_MagusCVTrigger_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_ACID_Groovebox-libpd plib_ACID_Groovebox-pdlang: golden/libpd/plib_ACID_Groovebox.out
	exact $@ $^
	trace $@ $^

plib_ACID_Groovebox_hv-hvcc: golden/hvcc-info/plib_ACID_Groovebox_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_PhaseClocks-libpd plib_PhaseClocks-pdlang: golden/libpd/plib_PhaseClocks.out
	exact $@ $^
	trace $@ $^

plib_PhaseClocks_hv-hvcc: golden/hvcc-sends-info/plib_PhaseClocks_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_messydelay-libpd plib_messydelay-pdlang: golden/libpd/plib_messydelay.out
	exact $@ $^
	trace $@ $^

plib_messydelay_hv-hvcc: golden/hvcc-info/plib_messydelay_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Cloud_Delay-libpd plib_Cloud_Delay-pdlang: golden/libpd/plib_Cloud_Delay.out
	exact $@ $^
	trace $@ $^

plib_Cloud_Delay_hv-hvcc: golden/hvcc-info/plib_Cloud_Delay_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_PD_Phaser-libpd: golden/libpd/plib_PD_Phaser.out
	snr $@ $^ 402.6
	trace $@ $^

plib_PD_Phaser-pdlang: golden/libpd/plib_PD_Phaser.out
	snr $@ $^ 139.65
	trace $@ $^

plib_PD_Phaser_hv-hvcc: golden/hvcc-info/plib_PD_Phaser_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__LICH_2LFO_GATER-libpd plib__LICH_2LFO_GATER-pdlang: golden/libpd/plib__LICH_2LFO_GATER.out
	exact $@ $^
	trace $@ $^

plib__LICH_2LFO_GATER_hv-hvcc: golden/hvcc-sends-info/plib__LICH_2LFO_GATER_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__LICH_Margot_Chorus-libpd: golden/libpd/plib__LICH_Margot_Chorus.out
	exact $@ $^
	trace $@ $^

plib__LICH_Margot_Chorus-pdlang: golden/libpd/plib__LICH_Margot_Chorus.out
	snr $@ $^ 154.22
	trace $@ $^

plib__LICH_Margot_Chorus_hv-hvcc: golden/hvcc-sends-info/plib__LICH_Margot_Chorus_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_FlynnsFrontier-libpd plib_FlynnsFrontier-pdlang: golden/libpd/plib_FlynnsFrontier.out
	exact $@ $^
	trace $@ $^

plib_FlynnsFrontier_hv-hvcc: golden/hvcc-sends-info/plib_FlynnsFrontier_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Granular_Delay-libpd: golden/libpd/plib_Granular_Delay.out
	exact $@ $^
	trace $@ $^

plib_Granular_Delay-pdlang: golden/libpd/plib_Granular_Delay.out
	snr $@ $^ 149.8
	trace $@ $^

plib_Granular_Delay_hv-hvcc: golden/hvcc-info/plib_Granular_Delay_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_sawcv8stamp-libpd plib_sawcv8stamp-pdlang: golden/libpd/plib_sawcv8stamp.out
	exact $@ $^
	trace $@ $^

plib_sawcv8stamp_hv-hvcc: golden/hvcc-info/plib_sawcv8stamp_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_sawcvstnoamp-libpd plib_sawcvstnoamp-pdlang: golden/libpd/plib_sawcvstnoamp.out
	exact $@ $^
	trace $@ $^

plib_sawcvstnoamp_hv-hvcc: golden/hvcc-info/plib_sawcvstnoamp_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Filtremolo-libpd plib_Filtremolo-pdlang: golden/libpd/plib_Filtremolo.out
	exact $@ $^
	trace $@ $^

plib_Filtremolo_hv-hvcc: golden/hvcc-info/plib_Filtremolo_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_FmPerc-libpd plib_FmPerc-pdlang: golden/libpd/plib_FmPerc.out
	exact $@ $^
	trace $@ $^

plib_FmPerc_hv-hvcc: golden/hvcc-info/plib_FmPerc_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Kick_Drum-libpd plib_Kick_Drum-pdlang: golden/libpd/plib_Kick_Drum.out
	exact $@ $^
	trace $@ $^

plib_Kick_Drum_hv-hvcc: golden/hvcc-info/plib_Kick_Drum_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_FmDroneDelay-libpd plib_FmDroneDelay-pdlang: golden/libpd/plib_FmDroneDelay.out
	exact $@ $^
	trace $@ $^

plib_FmDroneDelay_hv-hvcc: golden/hvcc-info/plib_FmDroneDelay_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Encrypter-libpd plib_Encrypter-pdlang: golden/libpd/plib_Encrypter.out
	exact $@ $^
	trace $@ $^

plib_Encrypter_hv-hvcc: golden/hvcc-info/plib_Encrypter_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Harmonic_Sweep-libpd plib_Harmonic_Sweep-pdlang: golden/libpd/plib_Harmonic_Sweep.out
	exact $@ $^
	trace $@ $^

plib_Harmonic_Sweep_hv-hvcc: golden/hvcc-info/plib_Harmonic_Sweep_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Desktop_Sampler-libpd plib_Desktop_Sampler-pdlang: golden/libpd/plib_Desktop_Sampler.out
	exact $@ $^
	trace $@ $^

plib_Desktop_Sampler_hv-hvcc: golden/hvcc-info/plib_Desktop_Sampler_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_PD_Sampler_Looper_tutorial-libpd plib_PD_Sampler_Looper_tutorial-pdlang: golden/libpd/plib_PD_Sampler_Looper_tutorial.out
	exact $@ $^
	trace $@ $^

plib_PD_Sampler_Looper_tutorial_hv-hvcc: golden/hvcc-info/plib_PD_Sampler_Looper_tutorial_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_MonoLooper-libpd plib_MonoLooper-pdlang: golden/libpd/plib_MonoLooper.out
	exact $@ $^
	trace $@ $^

plib_MonoLooper_hv-hvcc: golden/hvcc-info/plib_MonoLooper_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_GlitchyMonoLooper-libpd plib_GlitchyMonoLooper-pdlang: golden/libpd/plib_GlitchyMonoLooper.out
	exact $@ $^
	trace $@ $^

plib_GlitchyMonoLooper_hv-hvcc: golden/hvcc-info/plib_GlitchyMonoLooper_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Quad_LFO-libpd plib_Quad_LFO-pdlang: golden/libpd/plib_Quad_LFO.out
	exact $@ $^
	trace $@ $^

plib_Quad_LFO_hv-hvcc: golden/hvcc-sends-info/plib_Quad_LFO_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_EggBeater-libpd plib_EggBeater-pdlang: golden/libpd/plib_EggBeater.out
	exact $@ $^
	trace $@ $^

plib_EggBeater_hv-hvcc: golden/hvcc-info/plib_EggBeater_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_quadsine-libpd: golden/libpd/plib_quadsine.out
	exact $@ $^
	trace-except $@ $^ 'io pair already connected|connection failed'

plib_quadsine-pdlang: golden/libpd/plib_quadsine.out
	snr $@ $^ 153.95
	trace-except $@ $^ 'io pair already connected|connection failed'

plib_quadsine_hv-hvcc: golden/hvcc-info/plib_quadsine_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Fascination_II-libpd: golden/libpd/plib_Fascination_II.out
	exact $@ $^
	trace $@ $^

plib_Fascination_II-pdlang: golden/libpd/plib_Fascination_II.out
	snr $@ $^ 150.43
	trace $@ $^

plib_Fascination_II_hv-hvcc: golden/hvcc-info/plib_Fascination_II_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_TralfamadorianDelay-libpd plib_TralfamadorianDelay-pdlang: golden/libpd/plib_TralfamadorianDelay.out
	snr $@ $^ 165.28
	trace $@ $^

plib_TralfamadorianDelay_hv-hvcc: golden/hvcc-sends-info/plib_TralfamadorianDelay_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_gamAray-libpd: golden/libpd/plib_gamAray.out
	exact $@ $^
	trace $@ $^

plib_gamAray-pdlang: golden/libpd/plib_gamAray.out
	snr $@ $^ 142.3
	trace $@ $^

plib_gamAray_hv-hvcc: golden/hvcc-sends-info/plib_gamAray_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_modulAtron-libpd plib_modulAtron-pdlang: golden/libpd/plib_modulAtron.out
	exact $@ $^
	trace $@ $^

plib_modulAtron_hv-hvcc: golden/hvcc-sends-info/plib_modulAtron_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Pluck-libpd plib_Pluck-pdlang: golden/libpd/plib_Pluck.out
	snr $@ $^ 393.92
	trace $@ $^

plib_Pluck_hv-hvcc: golden/hvcc-sends-info/plib_Pluck_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_FmDronePoly-libpd plib_FmDronePoly-pdlang: golden/libpd/plib_FmDronePoly.out
	exact $@ $^
	trace $@ $^

plib_FmDronePoly_hv-hvcc: golden/hvcc-info/plib_FmDronePoly_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__Lich_Polysequencer-libpd plib__Lich_Polysequencer-pdlang: golden/libpd/plib__Lich_Polysequencer.out
	exact $@ $^
	trace $@ $^

plib__Lich_Polysequencer_hv-hvcc: golden/hvcc-sends-info/plib__Lich_Polysequencer_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib_Karl_bird_generator-libpd plib_Karl_bird_generator-pdlang: golden/libpd/plib_Karl_bird_generator.out
	exact $@ $^
	trace $@ $^

plib_Karl_bird_generator_hv-hvcc: golden/hvcc-info/plib_Karl_bird_generator_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

plib__Lich_Randelope-libpd plib__Lich_Randelope-pdlang: golden/libpd/plib__Lich_Randelope.out
	exact $@ $^
	trace $@ $^

plib__Lich_Randelope_hv-hvcc: golden/hvcc-sends-info/plib__Lich_Randelope_hv.out
	exact $@ $^
	trace $@ $^
	param-info $@ $^
	fma $@ $^

