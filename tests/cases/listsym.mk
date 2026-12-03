# `list fromsymbol` and `list tosymbol` on the static loadbang schedule in libpd and pdlang mode
# (docs/DESIGN-control-runtime.md, "list fromsymbol / list tosymbol"): Pd's `list fromsymbol` has only a symbol
# method, which outputs the bytes of the symbol's name as a list of floats (`list_fromsymbol_symbol`, src/x_list.c
# at f009fd8d), and `list tosymbol` only a list method, which outputs the symbol whose characters are the list's
# codes, a symbol atom read as 0 and the first 0 ending it (`list_tosymbol_list`); a bang, a float or a `symbol`
# message reaches the list method through Pd's default methods (src/m_class.c). Each patch runs from its loadbang
# alone and drives a `dac~`; each row checks the audio and the trace in libpd and pdlang mode vs libpd. What the
# static schedule does not model, and the run-time queue, are refused by name. hvcc mode refuses both (hvcc's
# `__list` has neither type): hvrefused.mk's `e02_list_unknown_type`.

# Six messages into one `list fromsymbol`: `symbol abc`, `list foo 7` (the symbol method takes `foo`), `symbol` (the
# empty symbol: the empty list, printed `bang`), `symbol Hz-9_x.`, `list stop` and a bang through `[symbol xyz]`;
# its output printed, counted by `list length` and spread by `unpack f f f`; a constant tone.
listsym-a_from-libpd listsym-a_from-pdlang: golden/libpd/listsym-a_from.out
	exact $@ $^
	trace $@ $^

# Seven messages into one `list tosymbol`: `list 97 98 99` (`abc`), a bang (the empty symbol), `65` (`A`), `list 104
# 105 0 106` (`hi`: the 0 ends it), `list 104 foo 106` (`h`: the symbol reads 0), `symbol x` (the empty symbol) and
# `list 72.9 105.2` (`Hi`: each code truncated); its output printed and back through `list fromsymbol`.
listsym-b_to-libpd listsym-b_to-pdlang: golden/libpd/listsym-b_to.out
	exact $@ $^
	trace $@ $^

# `[symbol ab( -> [list fromsymbol]` into signal objects: the two codes through `unpack f f` summed / 400 into the
# left channel's `sig~`, the length / 4 into the right's.
listsym-c_lift-libpd listsym-c_lift-pdlang: golden/libpd/listsym-c_lift.out
	exact $@ $^
	trace $@ $^

# Refused: a list of floats into `list fromsymbol` (vanilla Pd posts "list fromsymbol: no method for 'float'").
listsym-d_fsfloat-libpd listsym-d_fsfloat-pdlang:
	refused $@ $^ '`list` (object 2): `list fromsymbol`: a message other than a symbol, or a list led by one (vanilla Pd posts "list fromsymbol: no method for '"'"'float'"'"'"), is not modelled by the static loadbang schedule'

# Refused: a message of another selector into `list tosymbol` (vanilla Pd posts "list tosymbol: no method for
# 'foo'").
listsym-e_tsany-libpd listsym-e_tsany-pdlang:
	refused $@ $^ '`list` (object 2): `list tosymbol`: a message of another selector than bang, float, symbol or list (vanilla Pd posts "list tosymbol: no method for '"'"'foo'"'"'") is not modelled by the static loadbang schedule'

# Refused: the code 200 (a byte outside ASCII) into `list tosymbol`.
listsym-f_tscode-libpd listsym-f_tscode-pdlang:
	refused $@ $^ '`list` (object 2): `list tosymbol`: a character code of 200 (only the codes of the characters `!` to `~` other than `,` `;` `\` `$$` are modelled) is not modelled by the static loadbang schedule'

# Refused: `list fromsymbol` and `list tosymbol` fed by a `metro`, on the run-time queue.
listsym-g_queue-libpd listsym-g_queue-pdlang:
	refused $@ $^ '`list fromsymbol` / `list tosymbol` on the run-time queue (a list whose length is a run-time symbol'"'"'s, or a symbol made at run time) is not modelled; only the static loadbang schedule lowers them (inside `list`, object 3)'
