# A load-time `resize N` against the table's other load-time uses, hand-written (docs/DESIGN-block-unit.md "BT5b25"):
# the resize is the table's size from the start only when, in Pd's load order (a `trigger` right to left, depth
# first), it runs before every other load-time use. `a_semi` resizes an 8-point table to 4 through a `;` part, then
# `tabwrite` writes 33 at 2 and 77 at 6 (Pd clips the index to 3), `array size` and `array get` print; `b_send` resizes
# through `[resize 4( -> [s NAME]` before `array size`. In `c_writefirst` the two writes come before the resize (Pd
# keeps 33 and drops 77), in `d_sizefirst` (`;` part) and `e_sendfirst` (`s NAME`) an `array size` does (Pd prints the
# old size): those tables are not sized from the resize, and the build refuses its second writer.
prsorder_a_semi-libpd prsorder_a_semi-pdlang: golden/libpd/prsorder_a_semi.out
	exact $@ $^
	trace $@ $^

prsorder_b_send-libpd prsorder_b_send-pdlang: golden/libpd/prsorder_b_send.out
	exact $@ $^
	trace $@ $^

prsorder_c_writefirst-libpd prsorder_c_writefirst-pdlang:
	refused $@ $^ "a second writer"

prsorder_d_sizefirst-libpd prsorder_d_sizefirst-pdlang:
	refused $@ $^ "a second writer"

prsorder_e_sendfirst-libpd prsorder_e_sendfirst-pdlang:
	refused $@ $^ "a second writer"
