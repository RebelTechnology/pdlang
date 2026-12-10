# Probes that reach a line of pdlang no other row reaches (docs/DESIGN-suite-legs.md section 7.5, step 11; tests/README.md
# "Coverage"), each named `jtop-<probe>`, with its `.events` where it has one; the `prc_*` roots load their region
# abstraction (`prcab_line`, `prcab_mul`, `prcab_clip`) from beside them. The RECEIVE_ALL arguments below compile
# the patches without events whose rows compile, or whose refusal depends on it, with `--host-receive-all`. Per
# probe: its `-libpd` and `-pdlang` rows where a pd-mode compile reaches such a line, against libpd's golden
# (`exact` and `trace`) when the mode compiles the patch, else `refused` with the start of the diagnostic; and an
# `-hvcc` row where the hvcc-mode compile does: against hvcc's own C (golden/hvcc/) when it compiles, else
# `refused`. Most are refusals: the table objects' and the run-time queue's rules for what they do not lower. Each
# check below exact has its tests/deviations.tsv line. A reworded diagnostic fails its row: update the text here,
# never the patch. `jtop-test-00-fire` and `jtop-test-01-fire` are verbatim copies of cases/hvctl.mk's hvcc speed
# patches, whose pd-mode compiles reach lines no other row does; their hvcc goldens' `-f` qualifier leaves the hvctl
# patches no libpd golden (tests/README.md "Golden qualifiers"), so their pd-mode rows are here, at FRAMES.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments").
RECEIVE_ALL.jtop-h09_liststore := 1
RECEIVE_ALL.jtop-p63c_line_ramp_interrupted := 1
RECEIVE_ALL.jtop-p13_table_list := 1
RECEIVE_ALL.jtop-h07_env := 1
RECEIVE_ALL.jtop-r146a_tabwrite_sig := 1
RECEIVE_ALL.jtop-r148d_float_written := 1
RECEIVE_ALL.jtop-r147f_float_in := 1
RECEIVE_ALL.jtop-ppm_e_names_print := 1
RECEIVE_ALL.jtop-q100b_delay_numeric_extras := 1
RECEIVE_ALL.jtop-prc_line_1024_4 := 1

jtop-h09_liststore-libpd jtop-h09_liststore-pdlang: golden/libpd/jtop-h09_liststore.out
	exact $@ $^
	trace $@ $^

jtop-h09_liststore-hvcc:
	refused $@ $^ '`list` (object 3): value computation is not modelled by the static loadbang schedule'

# Loads its region abstraction prcab_line.pd.
jtop-prc_line_1024_4-libpd jtop-prc_line_1024_4-pdlang:
	refused $@ $^ '`block~` (object 7): reblocks its canvas (a block size other than 64, an overlap other'

jtop-prc_line_1024_4-hvcc:
	refused $@ $^ 'unsupported object class'

jtop-r148g_mixed-libpd jtop-r148g_mixed-pdlang:
	refused $@ $^ '`tabosc4~` (object 3): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r148g_mixed-hvcc:
	refused $@ $^ '`tabosc4~` (object 3): pdlang lowers `tabosc4~` in hvcc mode only as libs/pd/tabosc4~.pd'

jtop-p63c_line_ramp_interrupted-libpd jtop-p63c_line_ramp_interrupted-pdlang: golden/libpd/jtop-p63c_line_ramp_interrupted.out
	exact $@ $^
	trace $@ $^

jtop-r147c_two_writers-libpd jtop-r147c_two_writers-pdlang:
	refused $@ $^ '`tabread~` (object 5): pdlang lowers `tabwrite~` in libpd and pdlang mode only as the one'

jtop-r147c_two_writers-hvcc:
	refused $@ $^ '`tabwrite~` (object 2): pdlang lowers `tabwrite~` in hvcc mode only as the one writer of'

jtop-r146k_ctl_tabread-libpd jtop-r146k_ctl_tabread-pdlang:
	refused $@ $^ '`tabread~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r146f_no_table-libpd jtop-r146f_no_table-pdlang:
	refused $@ $^ '`tabread~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r146f_no_table-hvcc:
	refused $@ $^ '`tabread~` (object 1): pdlang lowers `tabread~` / `tabread4~` in hvcc mode only over a'

jtop-r148d_float_written-libpd jtop-r148d_float_written-pdlang:
	refused $@ $^ '`tabwrite~` (object 6): pdlang lowers `tabwrite~` in libpd and pdlang mode only as the'

jtop-r148d_float_written-hvcc: golden/hvcc/jtop-r148d_float_written.out
	exact $@ $^
	trace $@ $^

jtop-r146j_send-libpd jtop-r146j_send-pdlang:
	refused $@ $^ '`tabread~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r146j_send-hvcc: golden/hvcc/jtop-r146j_send.out
	exact $@ $^
	trace $@ $^

jtop-r148f_subpatch-libpd jtop-r148f_subpatch-pdlang:
	refused $@ $^ '`tabosc4~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r148f_subpatch-hvcc:
	refused $@ $^ '`tabosc4~` (object 1): inside a signal sub-patch: hvcc runs a sub-graph at its own place'

jtop-r147e_ctl_tabread-libpd jtop-r147e_ctl_tabread-pdlang:
	refused $@ $^ '`tabread` (object 9): `tabread` over table `r147e`: `tabwrite~` (object 2) may write it'

jtop-r147e_ctl_tabread-hvcc:
	refused $@ $^ '`tabwrite~` (object 2): pdlang lowers `tabwrite~` in hvcc mode only as the one writer of'

jtop-p13_table_list-libpd jtop-p13_table_list-pdlang: golden/libpd/jtop-p13_table_list.out
	exact $@ $^
	trace $@ $^

jtop-r148b_set-libpd jtop-r148b_set-pdlang:
	refused $@ $^ '`tabosc4~` (object 2): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r148b_set-hvcc:
	refused $@ $^ '`tabosc4~` (object 2): pdlang lowers `tabosc4~` in hvcc mode only as libs/pd/tabosc4~.pd'

jtop-q100b_delay_numeric_extras-libpd jtop-q100b_delay_numeric_extras-pdlang:
	refused $@ $^ '`delay` (object 4): `delay` creation arg 3 (the time unit) is not a symbol: vanilla Pd does not create the object (bad arguments)'

jtop-r148h_two_tables-libpd jtop-r148h_two_tables-pdlang:
	refused $@ $^ '`tabosc4~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r148h_two_tables-hvcc:
	refused $@ $^ '`table` (object 4): control table `r148h`: a second table of the same name (tables are'

jtop-r149f_sigin-libpd jtop-r149f_sigin-pdlang jtop-r149f_sigin-hvcc:
	refused $@ $^ '`tabplay~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r146g_two_names-libpd jtop-r146g_two_names-pdlang:
	refused $@ $^ '`tabread~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r146g_two_names-hvcc:
	refused $@ $^ '`tabread~` (object 1): pdlang lowers `tabread~` / `tabread4~` in hvcc mode only over a'

jtop-ptextcap_a_get-hvcc:
	refused $@ $^ '`text` (object 8): is not lowered by the run-time control queue'

# A region abstraction compiled as a root patch.
jtop-prcab_i04-libpd jtop-prcab_i04-pdlang:
	refused $@ $^ '`inlet~` (object 0): an `inlet~` / `outlet~` on the top-level patch is not lowered by'

jtop-prcab_i04-hvcc:
	refused $@ $^ '`inlet~` (object 0): top-level graphs may not contain inlet~ or outlet~ objects (use adc~'

jtop-r149e_subpatch-libpd jtop-r149e_subpatch-pdlang:
	refused $@ $^ '`tabplay~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r149e_subpatch-hvcc:
	refused $@ $^ '`tabplay~` (object 1): inside a signal sub-patch: hvcc runs a sub-graph at its own place'

jtop-r149g_two_tables-libpd jtop-r149g_two_tables-pdlang jtop-r149g_two_tables-hvcc:
	refused $@ $^ '`tabplay~` (object 1): pdlang lowers `tabread~` / `tabread4~` / `tabosc4~` / `tabplay~`'

jtop-r147d_ctl_tabwrite-libpd jtop-r147d_ctl_tabwrite-pdlang:
	refused $@ $^ '`tabwrite` (object 9): `tabwrite` over table `r147d`: `tabwrite~` (object 2) may write it'

jtop-r147d_ctl_tabwrite-hvcc:
	refused $@ $^ '`tabwrite` (object 9): pdlang lowers a control `tabwrite` in hvcc mode on the run-time'

jtop-h07_env-libpd jtop-h07_env-pdlang: golden/libpd/jtop-h07_env.out
	exact $@ $^
	trace $@ $^

jtop-h07_env-hvcc:
	refused $@ $^ '`sig~` (object 5): is not lowered by the run-time control queue'

jtop-ppm_e_names_print-libpd jtop-ppm_e_names_print-pdlang:
	refused $@ $^ '`popmenu` (object 3): class `popmenu` is not lowered by pdlang: it is not a vanilla Pd'

jtop-ppm_e_names_print-hvcc: golden/hvcc/jtop-ppm_e_names_print.out
	exact $@ $^
	trace $@ $^

# Loads its region abstraction prcab_mul.pd.
jtop-prc_mul_64_1a-libpd jtop-prc_mul_64_1a-pdlang: golden/libpd/jtop-prc_mul_64_1a.out
	exact $@ $^
	trace $@ $^

# Loads its region abstraction prcab_clip.pd.
jtop-prc_clip_64_1a-libpd jtop-prc_clip_64_1a-pdlang: golden/libpd/jtop-prc_clip_64_1a.out
	exact $@ $^
	trace $@ $^

# hvcc renders no golden of it: its host event's receive `c0` is a plain `r`, which hvcc does not expose
jtop-prc_clip_64_1a-hvcc:
	compiles $@ $^

# hvcc's tests/pd/speed/test-00-fire.pd and test-01-fire.pd (cases/hvctl.mk's hvctl-test-00-fire and
# hvctl-test-01-fire, whose -f312064 hvcc goldens leave them no libpd golden), in the pd modes at FRAMES
jtop-test-00-fire-libpd jtop-test-00-fire-pdlang: golden/libpd/jtop-test-00-fire.out
	exact $@ $^
	trace $@ $^

jtop-test-01-fire-libpd jtop-test-01-fire-pdlang: golden/libpd/jtop-test-01-fire.out
	exact $@ $^
	trace $@ $^

jtop-r149h_start-libpd jtop-r149h_start-pdlang jtop-r149h_start-hvcc:
	refused $@ $^ '`tabplay~` (object 2): `tabplay~` takes `bang`, a float, a list `ONSET LENGTH` and `stop`'

jtop-r147f_float_in-libpd jtop-r147f_float_in-pdlang:
	refused $@ $^ '`tabwrite~` (object 2): a float into `tabwrite~`'

jtop-r147f_float_in-hvcc: golden/hvcc/jtop-r147f_float_in.out
	exact $@ $^
	trace $@ $^

jtop-r146a_tabwrite_sig-libpd jtop-r146a_tabwrite_sig-pdlang: golden/libpd/jtop-r146a_tabwrite_sig.out
	exact $@ $^
	trace $@ $^
