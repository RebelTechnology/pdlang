# The FFT-corpus patch timbrestamp1's window table, hand-written (docs/DESIGN-block-unit.md "BT5b24"): a `resize N` that
# only load time sends to a table through a message box's `;` part is the table's size from the start. The destination
# is a literal name (`a_lit`), or a dollar symbol realised from the box's load message, `[$0] -> [pack f f] ->
# [; $1-tbl resize $2(` (`b_doll`); `array size` prints the new size. `c_fill` is timbrestamp1's shape: the dollar
# resize to 256, then an `until` -> `tabwrite` ramp fill, read by a `tabreceive~` in a `block~ 256` canvas. In `d_recv`
# the box's second `;` part goes to a `receive`, which still gets it.
ptsresize_a_lit-libpd ptsresize_a_lit-pdlang: golden/libpd/ptsresize_a_lit.out
	exact $@ $^
	trace $@ $^

ptsresize_b_doll-libpd ptsresize_b_doll-pdlang: golden/libpd/ptsresize_b_doll.out
	exact $@ $^
	trace $@ $^

ptsresize_c_fill-libpd ptsresize_c_fill-pdlang: golden/libpd/ptsresize_c_fill.out
	exact $@ $^
	trace $@ $^

ptsresize_d_recv-libpd ptsresize_d_recv-pdlang: golden/libpd/ptsresize_d_recv.out
	exact $@ $^
	trace $@ $^
