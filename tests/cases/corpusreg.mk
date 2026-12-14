# Shapes of third-party GUI patches (PdParty's droidparty and gui tests, rjlib's help patches, Pd's doc
# 2.control.examples/21.markov.chain) that an earlier tree built and the pd modes refuse now. A public build
# exposes a plain receive to the host only with an attribute, `--host-receive`, as a MIDI input or as a value
# GUI's receive with no in-patch sender (docs/CLI.md, the host messages): a patch whose only input is a GUI box
# with no receive name, or a receive the patch's own GUI sends to, has no host entry, so its control takes the
# static loadbang schedule, which refuses the GUI's chain. Each shape is valid in Pd (no post at load; Pd prints
# nothing and plays the tone, or silence where the gain receive is never sent). `--host-receive-all` and `-fhost-gui`
# build every shape but pcrg_f_atomhash (`-fhost-gui` also refuses pcrg_b_radiosel's chain with a second number
# box on the same receive name). hvcc mode has no row: the patches are libpd hosts' GUI patches.

# A toggle with only a send name, into a receive feeding a `sel` (droidparty toggle, rjlib m_thresholds).
pcrg_a_tglsel-libpd pcrg_a_tglsel-pdlang:
	refused $@ $^ "runtime / host input is outside the static loadbang schedule"

# A radio with only a send name, into a receive whose `sel` sets a number box (gui/number2-width,
# droidparty display-rcv; a `route` or `float` in rjlib g_nbx-help, gui/radio, gui/number, gui/inits).
pcrg_b_radiosel-libpd pcrg_b_radiosel-pdlang:
	refused $@ $^ "value computation is not modelled by the static loadbang schedule"

# A slider with only a send name, into a receive wired to a `*~`'s right inlet (droidparty hslider-range).
pcrg_c_hslsig-libpd pcrg_c_hslsig-pdlang:
	refused $@ $^ "has no scalar arg and no signal on inlet 1"

# A bang box with no names into a `float`, a `select` and two `random`s sent back through a radio into the
# float's right inlet (21.markov.chain).
pcrg_d_bngfloat-libpd pcrg_d_bngfloat-pdlang:
	refused $@ $^ "value computation is not modelled by the static loadbang schedule"

# A loadbang `metro` counter whose bangs reach a bang box's receive name (droidparty bang-driven): refused when
# the counter's `f` is saved before the `metro`, built on the run-time queue when the `metro` is saved first.
pcrg_e_metrofirst-libpd pcrg_e_metrofirst-pdlang:
	refused $@ $^ "value computation is not modelled by the static loadbang schedule"

pcrg_e_metrolast-libpd pcrg_e_metrolast-pdlang: golden/libpd/pcrg_e_metrolast.out
	exact $@ $^
	trace $@ $^

# A number box whose saved names hold `#0` (Pd's `$0`) and a `nbx` of the same names, both receiving from a
# `[s $0-pv-in]` no message reaches (gui/dollartest).
pcrg_f_atomhash-libpd pcrg_f_atomhash-pdlang:
	refused $@ $^ 'the `#X floatatom` record is not lowered by pdlang yet'
