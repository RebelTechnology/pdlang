# A signal receive no connected writer feeds, in libpd and pdlang mode vs libpd: an `r~` with no `s~` of its name
# (Pd's `sigreceive_set` finds no sender and `sigreceive_perform` writes zeros), an `r~` whose only `s~` has no
# connected input (it sends its zero input), and a `catch~` with no `throw~` of its name or none with a connected input
# (its summing buffer stays zero), at the root and inside a signal sub-patch. Each compiles as a zero signal with an
# `unsent-receive` warning (docs/CLI.md "Warnings"); hvcc mode refuses them (hvcc drops the box), so no hvcc row. Each
# row checks the audio, the print trace and the warning; an `r~` with no `s~` of its name makes Pd post
# "error: receive~ zz: no matching send" at DSP start, which pdlang does not print (`trace-except`).

un_a_nosend-libpd un_a_nosend-pdlang: golden/libpd/un_a_nosend.out
	exact $@ $^
	trace-except $@ $^ "^error: receive~ zz: no matching send"
	warned $@ $^ '`r~` (object 1): no s~ is named `zz`: it reads zero'

un_b_nothrow-libpd un_b_nothrow-pdlang: golden/libpd/un_b_nothrow.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`catch~` (object 1): no throw~ is named `zz`: it outputs zero'

un_d_chain-libpd un_d_chain-pdlang: golden/libpd/un_d_chain.out
	exact $@ $^
	trace-except $@ $^ "^error: receive~ zz: no matching send"
	warned $@ $^ '`r~` (object 2): no s~ is named `zz`: it reads zero'

un_e_subrecv-libpd un_e_subrecv-pdlang: golden/libpd/un_e_subrecv.out
	exact $@ $^
	trace-except $@ $^ "^error: receive~ zz: no matching send"
	warned $@ $^ '`r~` (object 0): no s~ is named `zz`: it reads zero'

un_f_subcatch-libpd un_f_subcatch-pdlang: golden/libpd/un_f_subcatch.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`catch~` (object 0): no throw~ is named `zz`: it outputs zero'

un_g_unconn-libpd un_g_unconn-pdlang: golden/libpd/un_g_unconn.out
	exact $@ $^
	trace $@ $^
	warned $@ $^ '`r~` (object 1): no s~ named `zz` has a connected input: it reads zero'
