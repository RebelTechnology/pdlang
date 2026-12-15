# Shapes of third-party GUI patches (PdParty's droidparty and gui tests, rjlib's help patches, Pd's doc
# 2.control.examples/21.markov.chain) that an earlier tree built. A public build exposes a plain receive to the
# host only with an attribute, `--host-receive`, as a MIDI input or as a value GUI's receive with no in-patch
# sender (docs/CLI.md, the host messages): a patch whose only input is a GUI box with no receive name, or a receive
# the patch's own GUI sends to, has no host entry, so its control takes the static loadbang schedule, which refuses
# the GUI's chain; the pd modes build such a refusal of a box's class on the run-time queue instead (the
# `queue-fallback` warning), and keep the other refusals. Each shape is valid in Pd (no post at load; Pd prints
# nothing and plays the tone, or silence where the gain receive is never sent). `--host-receive-all` builds every
# shape, `-fhost-gui` every shape but pcrg_f_atomhash (its number box shares a receive name with the `nbx`, a sharing
# that flag's lowering keeps refused). hvcc mode has no row: the patches are libpd hosts' GUI patches.

# A toggle with only a send name, into a receive feeding a `sel` (droidparty toggle, rjlib m_thresholds).
pcrg_a_tglsel-libpd pcrg_a_tglsel-pdlang: golden/libpd/pcrg_a_tglsel.out
	exact $@ $^
	trace $@ $^

# A radio with only a send name, into a receive whose `sel` sets a number box (gui/number2-width,
# droidparty display-rcv; a `route` or `float` in rjlib g_nbx-help, gui/radio, gui/number, gui/inits).
pcrg_b_radiosel-libpd pcrg_b_radiosel-pdlang: golden/libpd/pcrg_b_radiosel.out
	exact $@ $^
	trace $@ $^

# A slider with only a send name, into a receive wired to a `*~`'s right inlet (droidparty hslider-range).
pcrg_c_hslsig-libpd pcrg_c_hslsig-pdlang:
	refused $@ $^ "has no scalar arg and no signal on inlet 1"

# A bang box with no names into a `float`, a `select` and two `random`s sent back through a radio into the
# float's right inlet (21.markov.chain).
pcrg_d_bngfloat-libpd pcrg_d_bngfloat-pdlang: golden/libpd/pcrg_d_bngfloat.out
	exact $@ $^
	trace $@ $^

# A loadbang `metro` counter whose bangs reach a bang box's receive name (droidparty bang-driven), the counter's
# `f` saved before or after the `metro`: both take the run-time queue for the `metro`, with no `queue-fallback`
# warning (the rows build with `-Werror=queue-fallback`, so one would refuse them).
WERROR.pcrg_e_metrofirst := queue-fallback
WERROR.pcrg_e_metrolast := queue-fallback
pcrg_e_metrofirst-libpd pcrg_e_metrofirst-pdlang: golden/libpd/pcrg_e_metrofirst.out
	exact $@ $^
	trace $@ $^

pcrg_e_metrolast-libpd pcrg_e_metrolast-pdlang: golden/libpd/pcrg_e_metrolast.out
	exact $@ $^
	trace $@ $^

# A number box whose saved names hold `#0` (Pd's `$0`) and a `nbx` of the same names, both receiving from a
# `[s $0-pv-in]` no message reaches (gui/dollartest): the two GUIs share one receive name.
pcrg_f_atomhash-libpd pcrg_f_atomhash-pdlang: golden/libpd/pcrg_f_atomhash.out
	exact $@ $^
	trace $@ $^

# The same pair fed from the host, each GUI with a send name of its own, once with the number box saved first and
# once with the `nbx` first: Pd's bus calls the newest-created GUI first, so each pair prints in reverse file order.
pcrg_f_atomfed-libpd pcrg_f_atomfed-pdlang: golden/libpd/pcrg_f_atomfed.out
	exact $@ $^
	trace $@ $^
