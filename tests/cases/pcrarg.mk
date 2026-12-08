# Typed creation arguments in libpd and pdlang mode (docs/DESIGN-parser.md 2.24): Pd's object maker marshals a box's
# creation arguments by the types its class's creator declares (`pd_typedmess`, src/m_class.c:1113-1124 at f009fd8d),
# so a symbol where `class_new` declares `A_FLOAT` / `A_DEFFLOAT` fails the box: Pd posts `bad arguments for message
# '<class>' to object 'objectmaker'` and `couldn't create`, and runs the patch without it. The class check refuses
# such a box with Pd's reason, connected or not (control/classes.rs `PD_TYPED_CREATORS`); a chain the never-fires
# pass drops that holds one is dropped with that reason as its warning, which is Pd's outcome. A `$`-led argument is
# the abstraction's to fill. The fed signal boxes are the census probes (`[sig~ 1]` into every inlet), `[+ foo]` and
# `table p145t foo` stand unconnected; two classes keep the earlier check that refuses them with its own text
# (`osc~`, `delay`). The `-hvcc` rows pin hvcc mode's own result, which this rule does not touch.

# `[lop~ foo]`, `[rpole~ foo]`, `[rzero~ foo]`, `[rzero_rev~ foo]`, `[phasor~ foo]`, `[cos~ foo]`, each fed.
pcra_a_lop-libpd pcra_a_lop-pdlang:
	refused $@ $^ '`lop~` (object 4): `lop~` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

pcra_b_rpole-libpd pcra_b_rpole-pdlang:
	refused $@ $^ '`rpole~` (object 4): `rpole~` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

pcra_c_rzero-libpd pcra_c_rzero-pdlang:
	refused $@ $^ '`rzero~` (object 4): `rzero~` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

pcra_d_rzrev-libpd pcra_d_rzrev-pdlang:
	refused $@ $^ '`rzero_rev~` (object 4): `rzero_rev~` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

pcra_e_phasor-libpd pcra_e_phasor-pdlang:
	refused $@ $^ '`phasor~` (object 4): `phasor~` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

# hvcc's own pd2hv rejects it, and hvcc mode refuses it with that reason (tests/cases/hvsymarg.mk).
pcra_e_phasor-hvcc:
	refused $@ $^ '`phasor~` (object 4): `phasor~` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy phasor cannot convert argument "frequency" with value "foo" to type float); hvcc rejects it too'

pcra_f_cos-libpd pcra_f_cos-pdlang:
	refused $@ $^ '`cos~` (object 4): `cos~` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

# `[table p145t foo]`, unconnected: the size slot is `A_DEFFLOAT`.
pcra_g_table-libpd pcra_g_table-pdlang:
	refused $@ $^ '`table` (object 4): `table` creation arg 2 is not a number: vanilla Pd does not create the object (bad arguments)'

# `[loadbang] -> [openpanel foo] -> [print]`: Pd does not create the `openpanel`, so nothing prints; the chain is
# dropped with Pd's reason. The libpd oracle renders no golden of a patch with a box Pd could not create.
pcra_h_open-libpd pcra_h_open-pdlang:
	warned $@ $^ '`openpanel` (object 4): `openpanel` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments), and every other box of the chain is fed only by it or by boxes that never send: the chain of 2 boxes is dropped'

# `[+ foo]` with no connection beside an audible `osc~`, and no other control box: hvcc mode builds it (k = 0).
pcra_i_plus-libpd pcra_i_plus-pdlang:
	refused $@ $^ '`+` (object 0): `+` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

pcra_i_plus-hvcc: golden/hvcc/pcra_i_plus.out
	exact $@ $^

# `[osc~ foo]` and `[delay foo]` keep the earlier check's refusal.
pcra_j_osc-libpd pcra_j_osc-pdlang:
	refused $@ $^ 'osc~ (object 1) has no numeric freq arg'

pcra_l_delay-libpd pcra_l_delay-pdlang:
	refused $@ $^ '`delay` (object 1): the delay time arg is not a number'

# `[pcra_kabs 220]`, whose `[phasor~ \$1]` takes the abstraction's argument: built, as Pd builds it.
pcra_k_dollar-libpd pcra_k_dollar-pdlang: golden/libpd/pcra_k_dollar.out
	exact $@ $^
	trace $@ $^
