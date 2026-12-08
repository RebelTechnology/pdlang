# A number where Pd's creator declares a table or delay-line name, in libpd and pdlang mode. The name slot is an
# `A_DEFSYM` (`delwrite~`, `delread~`, `delread4~` / `vd~`, src/d_delay.c:194-197, 308-310, 431-433; `table`,
# src/x_array.c:900-901 at f009fd8d), which Pd's object maker reads by `pd_typedmess` (src/m_class.c:1127-1146): a
# nonzero number there fails the box (Pd posts `bad arguments for message '<class>' to object 'objectmaker'` and
# `couldn't create`), and a 0 is the empty symbol. A `delwrite~` of the empty name is named `delwrite~`
# (src/d_delay.c:93), so a reader named `delwrite~` reads it; a reader named 0 finds no line and outputs zeros, with
# no post. pdlang refuses each box Pd does not create with Pd's reason (lower/delay.rs `pd_numeric_name`,
# control/classes.rs `PD_TYPED_CREATORS`), builds a `delwrite~ 0` as Pd's line `delwrite~`, and refuses a reader
# named 0 as it refuses any reader no `delwrite~` writes. hvcc mode keeps its own refusal of a numeric name.

# `osc~ -> [delwrite~ 3 100]`, `[delread~ 3 10] -> *~ 0.1 -> dac~`: Pd creates neither box and renders silence.
dlnm_a_delwnum-libpd dlnm_a_delwnum-pdlang:
	refused $@ $^ 'delwrite~ (object 1) has a numeric table name `3`: vanilla Pd does not create the object (bad arguments: its name argument is a symbol, src/m_class.c `pd_typedmess`)'

# `[table 5 64]`, no reader, beside `osc~ -> *~ 0.1 -> dac~`: Pd does not create the `table`.
dlnm_b_table-libpd dlnm_b_table-pdlang:
	refused $@ $^ '`table` (object 3): `table` creation arg 1 is a nonzero number where Pd reads a symbol (a name): vanilla Pd does not create the object (bad arguments)'

# `[vd~ 3]` (fed `sig~ 3`) beside `osc~ -> [delwrite~ a 100]`, `[delread~ a 5]`: Pd does not create the `vd~`.
dlnm_c_vdnum-libpd dlnm_c_vdnum-pdlang:
	refused $@ $^ 'vd~ (object 4) has a numeric table name `3`: vanilla Pd does not create the object (bad arguments: its name argument is a symbol, src/m_class.c `pd_typedmess`)'

# `osc~ -> [delwrite~ 0 100]`, `[delread~ 0 10] -> *~ 0.1 -> dac~`: Pd creates both boxes; the reader finds no line
# and Pd renders silence.
dlnm_d_delw0-libpd dlnm_d_delw0-pdlang:
	refused $@ $^ 'delread~ (object 2) has a numeric table name `0`: vanilla Pd reads it as the empty symbol, creates the box and finds no delay line of that name, so it outputs zeros; pdlang does not lower a delay reader no delwrite~ writes'

# `osc~ -> [delwrite~ 0 100]`, read by `[delread~ delwrite~ 10]` (left) and `[vd~ delwrite~]` at 3 ms (right):
# Pd's line named `delwrite~`, built.
dlnm_e_delw0rd-libpd dlnm_e_delw0rd-pdlang: golden/libpd/dlnm_e_delw0rd.out
	exact $@ $^
	trace $@ $^
