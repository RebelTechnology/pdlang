# A symbol creation argument in hvcc mode (docs/HVCC-SCOPE.md section 1): hvcc's pd2hv forces some creation
# arguments to a float when it makes the Heavy object a class's libs/pd abstraction passes them to (Python's `float()`,
# `HeavyObject.force_arg_type`), and a symbol there fails hvcc's generation with `Heavy <obj> cannot convert argument
# "<name>" with value "<v>" to type float`. The class check refuses such a box with that reason, connected or not
# (control/classes.rs `HV_FLOAT_ARG_CLASSES`); `[phasor~ foo]` is `pcra_e_phasor-hvcc` (tests/cases/pcrarg.mk). The
# classes whose abstraction leaves the argument as text, or a slot the abstraction does not read, hvcc builds: those
# rows are exact vs hvcc's own render. The libpd / pdlang mode result of each box is Pd's (tests/cases/pcrarg.mk).

# Refused: `[osc~ foo]`, `[sig~ foo]`, `[div foo]`, `[int foo]`, `[i foo]`, `[spigot foo]`, `[pipe foo]`
# (unconnected), `[env~ foo]` and `[env~ 1024 foo]` (fed), and `[hsya_dabs foo]`, whose unconnected `[phasor~ \$1]`
# takes it.
hsya_osc-hvcc:
	refused $@ $^ '`osc~` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy phasor cannot convert argument "frequency" with value "foo" to type float); hvcc rejects it too'

# A box the signal lowering reaches keeps that lowering's refusal, which comes before the class check: a fed
# `[osc~ foo]`.
hsya_oscfed-hvcc:
	refused $@ $^ 'osc~ (object 1) has no numeric freq arg'

hsya_sig-hvcc:
	refused $@ $^ '`sig~` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy var cannot convert argument "k" with value "foo" to type float); hvcc rejects it too'

hsya_env-hvcc:
	refused $@ $^ '`env~` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy __env~f cannot convert argument "windowSize" with value "foo" to type float); hvcc rejects it too'

hsya_env2-hvcc:
	refused $@ $^ '`env~` creation arg 2 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy __env~f cannot convert argument "period" with value "foo" to type float); hvcc rejects it too'

hsya_div-hvcc:
	refused $@ $^ '`div` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy __intdiv cannot convert argument "k" with value "foo" to type float); hvcc rejects it too'

hsya_int-hvcc:
	refused $@ $^ '`int` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy if cannot convert argument "k" with value "foo" to type float); hvcc rejects it too'

hsya_i-hvcc:
	refused $@ $^ '`i` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy if cannot convert argument "k" with value "foo" to type float); hvcc rejects it too'

hsya_spigot-hvcc:
	refused $@ $^ '`spigot` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy if cannot convert argument "k" with value "foo" to type float); hvcc rejects it too'

hsya_pipe-hvcc:
	refused $@ $^ '`pipe` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy __delay cannot convert argument "delay" with value "foo" to type float); hvcc rejects it too'

hsya_dollar-hvcc:
	refused $@ $^ '`phasor~` creation arg 1 is not a number: hvcc'"'"'s pd2hv fails the box (Heavy phasor cannot convert argument "frequency" with value "foo" to type float); hvcc rejects it too'

# Built by hvcc with `foo` as the creation argument, each unconnected beside the audible `osc~`: `lop~`, `hip~`,
# `bp~`, `biquad~`, `clip~`, `[phasor~ 1 foo]` (its abstraction reads `\$1` only), `f`, `float`, `moses`, `swap`,
# `change`, `clip`, `metro`, `line`, `makenote`, `loadbang`. In the audible path the signal lowering refuses the five
# filters' and `clip~`'s symbol argument, which hvcc builds.
hsya_lop-hvcc: golden/hvcc/hsya_lop.out
	exact $@ $^
	trace $@ $^

hsya_hip-hvcc: golden/hvcc/hsya_hip.out
	exact $@ $^
	trace $@ $^

hsya_bp-hvcc: golden/hvcc/hsya_bp.out
	exact $@ $^
	trace $@ $^

hsya_biquad-hvcc: golden/hvcc/hsya_biquad.out
	exact $@ $^
	trace $@ $^

hsya_clipsig-hvcc: golden/hvcc/hsya_clipsig.out
	exact $@ $^
	trace $@ $^

hsya_phasor2-hvcc: golden/hvcc/hsya_phasor2.out
	exact $@ $^
	trace $@ $^

hsya_f-hvcc: golden/hvcc/hsya_f.out
	exact $@ $^
	trace $@ $^

hsya_float-hvcc: golden/hvcc/hsya_float.out
	exact $@ $^
	trace $@ $^

hsya_moses-hvcc: golden/hvcc/hsya_moses.out
	exact $@ $^
	trace $@ $^

hsya_swap-hvcc: golden/hvcc/hsya_swap.out
	exact $@ $^
	trace $@ $^

hsya_change-hvcc: golden/hvcc/hsya_change.out
	exact $@ $^
	trace $@ $^

hsya_clip-hvcc: golden/hvcc/hsya_clip.out
	exact $@ $^
	trace $@ $^

hsya_metro-hvcc: golden/hvcc/hsya_metro.out
	exact $@ $^
	trace $@ $^

hsya_line-hvcc: golden/hvcc/hsya_line.out
	exact $@ $^
	trace $@ $^

hsya_makenote-hvcc: golden/hvcc/hsya_makenote.out
	exact $@ $^
	trace $@ $^

hsya_loadbang-hvcc: golden/hvcc/hsya_loadbang.out
	exact $@ $^
	trace $@ $^
