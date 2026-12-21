# hvcc mode's handling of Pd's `#X listbox` record: an unconnected listbox (after the other boxes, and between them,
# where pdlang keeps Pd's box numbering for the wires that follow it) is dropped with its `dropped-box` warning; a
# listbox fed by an `@hv_param` receive is refused by the run-time control queue; a listbox fed by a plain receive
# the host may send (its RECEIVE_ALL argument) is refused at the record, with its source line and canvas position.
# hvcc itself rejects every `#X listbox` line ("Don't know how to parse line"), connected or not, so no row has a
# golden: each passes on the compile's diagnostic text alone. A reworded diagnostic fails its row: update the text
# here, never the patch.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
RECEIVE_ALL.hvlbx_recv := 1

hvlbx_last-hvcc:
	warned $@ $^ '`listbox` (object 3): an unconnected, unnamed `#X listbox` record has no effect without input: dropped'

hvlbx_mid-hvcc:
	warned $@ $^ '`listbox` (object 1): an unconnected, unnamed `#X listbox` record has no effect without input: dropped'

hvlbx_fed-hvcc:
	refused $@ $^ '`listbox` (object 4): is not lowered by the run-time control queue'

hvlbx_recv-hvcc:
	refused $@ $^ '`listbox` (object 1): the `#X listbox` record is not lowered by pdlang; hvcc rejects it too ("Don'"'"'t know how to parse line")'
