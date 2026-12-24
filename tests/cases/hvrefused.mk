# hvcc mode's refusals: each patch is a shape hvcc mode refuses, with a diagnostic naming the box and the cause
# (hvcc rejects it too, or its hvcc behaviour is not verified), and what libpd and pdlang mode make of the same patch.
# Each patch has a row per mode. The `-hvcc` row passes when the compile is refused with the diagnostic text; the
# `-libpd` and `-pdlang` rows either pass when the patch compiles (`compiles`: the compiler accepts it, no claim about
# its sound) or are `refused` with their own text, deviations.tsv saying what Pd does with the patch. The family only
# compiles (COMPILE_ONLY): nothing renders, so no row has a golden, and a patch whose output is to be judged goes to
# another family. A reworded diagnostic fails its row: update the text here, never the patch. hvcc mode refuses one patch
# only when its plain receives are exposed to the host, as every hvcc parity build exposes them (its RECEIVE_ALL
# argument).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
COMPILE_ONLY.hvrefused := 1
RECEIVE_ALL.h100_del_extra_args := 1

# delay lines
e_dollar-hvcc:
	refused $@ $^ 'delwrite~ (object 1) table name `$$1` contains `$$`: dollar-argument names are not supported'

e_dollar-libpd e_dollar-pdlang:
	refused $@ $^ 'delwrite~ (object 1) table `delwrite~` has no delread~ / vd~: not supported (unverified)'

e_dupw-hvcc:
	refused $@ $^ 'delwrite~ (object 2) table `a` is already written by delwrite~ (object 1): two delwrite~ with one name are not supported'

e_dupw-libpd e_dupw-pdlang:
	refused $@ $^ 'delwrite~ (object 2) table `a` is already written by delwrite~ (object 1): two delwrite~ with one name are not supported'

e_long-hvcc:
	refused $@ $^ 'delread~ (object 2) delay 15 ms is longer than its delwrite~ `a` (10 ms): not supported (hvcc'"'"'s head wraps the u32 and asserts)'

e_long-libpd e_long-pdlang:
	compiles $@ $^

e_nowriter-hvcc:
	refused $@ $^ 'delread~ (object 1) reads table `zz` but no delwrite~ writes it'

e_nowriter-libpd e_nowriter-pdlang:
	compiles $@ $^

h2_nowriter-hvcc:
	refused $@ $^ 'vd~ (object 1) reads table `nobody` but no delwrite~ writes it (and there is no `table del-nobody <size>`)'

h2_nowriter-libpd h2_nowriter-pdlang:
	compiles $@ $^

h4_dollar-hvcc:
	refused $@ $^ 'delwrite~ (object 1) table name `\$$1-a` contains `$$`: dollar-argument names are not supported'

h4_dollar-libpd h4_dollar-pdlang:
	compiles $@ $^

h5_vdtime_from_delay-hvcc:
	refused $@ $^ 'vd~ (object 4) delay time depends on the delay-line read (object 2): that schedule is not verified'

h5_vdtime_from_delay-libpd h5_vdtime_from_delay-pdlang:
	refused $@ $^ 'vd~ (object 4) delay time depends on the delay-line read (object 2): that schedule is not verified'

# signal fan-in
k4_refused_mulzero_fanin-hvcc:
	refused $@ $^ 'object 4 inlet 1 has 2 signal connections and one comes from `*~ 0` (object 3), which hvcc deletes with its connections: that fan-in is not verified'

k4_refused_mulzero_fanin-libpd k4_refused_mulzero_fanin-pdlang:
	compiles $@ $^

# the static control schedule
h05_env-hvcc:
	refused $@ $^ '`env~` (object 10): control that reads a signal is outside the static loadbang schedule'

h05_env-libpd h05_env-pdlang:
	compiles $@ $^

h10_self_retrigger-hvcc:
	refused $@ $^ '`del` (object 3): a del reached from more than one scheduled instant (a self-retriggering del / metro-like loop, or a del re-armed by a later del) is outside the static schedule'

h10_self_retrigger-libpd h10_self_retrigger-pdlang:
	compiles $@ $^

h11_msg_into_dac-hvcc:
	refused $@ $^ 'message edge from `msg` (object 9) into the signal-only object `dac~` (object 2) inlet 0: a message edge into a signal-only object is not supported'

h11_msg_into_dac-libpd h11_msg_into_dac-pdlang:
	compiles $@ $^

h12_signal_into_msg-hvcc:
	refused $@ $^ 'signal outlet 0 of [line~] (object 1) is connected to a control inlet of [message box] (object 9)'

h12_signal_into_msg-libpd h12_signal_into_msg-pdlang:
	refused $@ $^ 'signal outlet 0 of [line~] (object 1) is connected to a control inlet of [message box] (object 9)'

h13_dollar0-hvcc:
	refused $@ $^ '`msg` (object 9): message atom `\$$0` ($$0 / non-numeric $$) is not supported'

h13_dollar0-libpd h13_dollar0-pdlang:
	compiles $@ $^

h17_del_units-hvcc:
	refused $@ $^ '`del` (object 3): del with more than one arg (time units) is not supported'

h17_del_units-libpd h17_del_units-pdlang:
	compiles $@ $^

h18_trigger_s-hvcc:
	refused $@ $^ '`t` (object 5): trigger cast `s` is not supported (only a, b, f)'

h18_trigger_s-libpd h18_trigger_s-pdlang:
	compiles $@ $^

# dac~ arguments and sig~ / osc~ messages
e01_dac_ch3-hvcc:
	refused $@ $^ 'dac~ (object 1) channel 3 is outside 1..2: pdlang renders stereo only'

e01_dac_ch3-libpd e01_dac_ch3-pdlang:
	refused $@ $^ 'dac~ (object 1) channel 3 is outside 1..2: pdlang renders stereo only'

e02_dac_ch0-hvcc:
	refused $@ $^ 'dac~ (object 1) channel 0 is outside 1..2: pdlang renders stereo only'

e02_dac_ch0-libpd e02_dac_ch0-pdlang:
	compiles $@ $^

e03_dac_nonint-hvcc:
	refused $@ $^ 'dac~ (object 1) channel argument `2.0` is not an integer (hvcc parses it with int())'

e03_dac_nonint-libpd e03_dac_nonint-pdlang:
	compiles $@ $^

e04_dac_symbol-hvcc:
	refused $@ $^ 'dac~ (object 1) channel argument `left` is not an integer (hvcc parses it with int())'

e04_dac_symbol-libpd e04_dac_symbol-pdlang:
	compiles $@ $^

e06_dac_inlet_beyond-hvcc:
	refused $@ $^ 'dac~ (object 2) has 1 inlet(s) but object 1 connects to inlet 1'

e06_dac_inlet_beyond-libpd e06_dac_inlet_beyond-pdlang:
	compiles $@ $^

e01_sig_plus_msg_freq-hvcc:
	refused $@ $^ 'osc~ (object 3) has a signal on its frequency inlet 0 and also a message edge into inlet 0 (from object 1): hvcc'"'"'s signal-rate __phasor~f ignores frequency messages, a mixed signal + message frequency inlet is not supported'

e01_sig_plus_msg_freq-libpd e01_sig_plus_msg_freq-pdlang:
	compiles $@ $^

e02_sig_into_phase-hvcc:
	refused $@ $^ 'osc~ (object 2) inlet 1 is connected (from object 0): only a constant osc~ <f> or loadbang-schedule messages into its frequency / phase inlets are supported (a signal-rate osc~ input is not)'

e02_sig_into_phase-libpd e02_sig_into_phase-pdlang:
	refused $@ $^ 'osc~ (object 2) inlet 1 is connected (from object 0): only a constant osc~ <f> or loadbang-schedule messages into its frequency / phase inlets are supported (a signal-rate osc~ input is not)'

e09_sig_inlet1-hvcc:
	refused $@ $^ 'message edge from `msg` (object 1) into `sig~` (object 2) inlet 1: sig~ has 1 inlet(s) in hvcc'

e09_sig_inlet1-libpd e09_sig_inlet1-pdlang:
	compiles $@ $^

e10_osc_inlet2-hvcc:
	refused $@ $^ 'message edge from `msg` (object 1) into `osc~` (object 2) inlet 2: osc~ has 2 inlet(s) in hvcc'

e10_osc_inlet2-libpd e10_osc_inlet2-pdlang:
	compiles $@ $^

e11_sig_symarg-hvcc:
	refused $@ $^ '`sig~` (object 2): a message-driven sig~ needs no creation arg or one number'

e11_sig_symarg-libpd e11_sig_symarg-pdlang:
	refused $@ $^ '`sig~` (object 2): a message-driven sig~ needs no creation arg or one number'

re2_dac_ch3-hvcc:
	refused $@ $^ 'dac~ (object 1) channel 3 is outside 1..2: pdlang renders stereo only'

re2_dac_ch3-libpd re2_dac_ch3-pdlang:
	refused $@ $^ 'dac~ (object 1) channel 3 is outside 1..2: pdlang renders stereo only'

re3_msg_into_abs-hvcc:
	refused $@ $^ 'message edge from `msg` (object 1) into the signal-only object `abs~` (object 2) inlet 0: a message edge into a signal-only object is not supported'

re3_msg_into_abs-libpd re3_msg_into_abs-pdlang:
	compiles $@ $^

# throw~ / catch~, samphold~ and the mtof~ family
e01_catch_inlet-hvcc:
	refused $@ $^ 'catch~ (object 2) has an incoming edge (from object 4): hvcc'"'"'s catch~ receive has no inlet (hv2ir: connects to out-of-range let)'

e01_catch_inlet-libpd e01_catch_inlet-pdlang:
	compiles $@ $^

e02_catch_nothrow-hvcc:
	refused $@ $^ 'catch~ (object 2) `b` has no connected throw~ with that name: hvcc drops it and its connections (not reproduced in pdlang)'

e02_catch_nothrow-libpd e02_catch_nothrow-pdlang:
	compiles $@ $^

e01_ftom_arg-hvcc:
	refused $@ $^ 'ftom~ (object 2) has 1 creation argument(s): hvcc'"'"'s libs/pd/ftom~.pd reads no `$$N`; pdlang lowers only the bare `ftom~` (argument handling not verified)'

e01_ftom_arg-libpd e01_ftom_arg-pdlang:
	compiles $@ $^

e02_powtodb_inlet1-hvcc:
	refused $@ $^ 'powtodb~ (object 3) inlet 1 is connected (from object 2): hvcc'"'"'s libs/pd/powtodb~.pd has one `inlet~` (the `__log2~f` chain'"'"'s input) and no inlet 1'

e02_powtodb_inlet1-libpd e02_powtodb_inlet1-pdlang:
	compiles $@ $^

e03_rmstodb_noinput-hvcc:
	refused $@ $^ 'rmstodb~ (object 0) has no signal into inlet 0: hvcc'"'"'s zero-buffer input to its `__log2~f` chain (logf(+0) = -inf) is not verified in pdlang'

e03_rmstodb_noinput-libpd e03_rmstodb_noinput-pdlang:
	compiles $@ $^

e08_mtof_arg-hvcc:
	refused $@ $^ 'mtof~ (object 1) has creation arguments: hvcc'"'"'s mtof~.pd declares none and ignoring them is not verified in pdlang'

e08_mtof_arg-libpd e08_mtof_arg-pdlang:
	compiles $@ $^

e11_dbtorms_inlet1-hvcc:
	refused $@ $^ 'dbtorms~ (object 2) inlet 1 is connected (from object 1); hvcc'"'"'s dbtorms~ has a single signal inlet (0)'

e11_dbtorms_inlet1-libpd e11_dbtorms_inlet1-pdlang:
	compiles $@ $^

e12_samphold_inlet2-hvcc:
	refused $@ $^ 'samphold~ (object 2) inlet 2 is connected (from object 1); hvcc'"'"'s samphold~ has two signal inlets (0 = x, 1 = control)'

e12_samphold_inlet2-libpd e12_samphold_inlet2-pdlang:
	compiles $@ $^

# control binops and non-finite arguments
e04_div_int_ub-hvcc:
	refused $@ $^ '`div` (object 2): `(int) 3000000000` (the div left operand) is undefined in C'

e04_div_int_ub-libpd e04_div_int_ub-pdlang:
	refused $@ $^ '`div` (object 2): `(int) 3000000000` (the div left operand) is undefined in C'

e05_binop_nan-hvcc:
	refused $@ $^ '`*` (object 2): the control binop result Mul(inf, 0) is NaN: its sign / payload is target-defined'

e05_binop_nan-libpd e05_binop_nan-pdlang:
	refused $@ $^ '`*` (object 2): the control binop result Mul(inf, 0) is NaN: its sign / payload is target-defined'

e06_b34_sig_inf-hvcc:
	refused $@ $^ '`sig~` (object 0) creation argument 1 is the text `inf`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e06_b34_sig_inf-libpd e06_b34_sig_inf-pdlang:
	compiles $@ $^

e07_b34_osc_nan-hvcc:
	refused $@ $^ '`osc~` (object 0) creation argument 1 is the text `nan`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e07_b34_osc_nan-libpd e07_b34_osc_nan-pdlang:
	refused $@ $^ 'osc~ (object 0) has no numeric freq arg'

e08_b34_mul_neginf-hvcc:
	refused $@ $^ '`*~` (object 1) creation argument 1 is the text `-inf`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e08_b34_mul_neginf-libpd e08_b34_mul_neginf-pdlang:
	compiles $@ $^

e09_b34_lop_inf-hvcc:
	refused $@ $^ '`lop~` (object 1) creation argument 1 is the text `inf`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e09_b34_lop_inf-libpd e09_b34_lop_inf-pdlang:
	refused $@ $^ 'lop~ (object 1) cutoff arg is not a number'

e10_b34_ctl_plus_NaN-hvcc:
	refused $@ $^ '`+` (object 2) creation argument 1 is the text `NaN`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e10_b34_ctl_plus_NaN-libpd e10_b34_ctl_plus_NaN-pdlang:
	refused $@ $^ '`+` (object 2): `+` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

e11_b34_clip_Infinity-hvcc:
	refused $@ $^ '`clip~` (object 1) creation argument 1 is the text `-Infinity`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e11_b34_clip_Infinity-libpd e11_b34_clip_Infinity-pdlang:
	refused $@ $^ 'clip~ (object 1) lower ($$1) arg is not a number'

j5x_selfcold_hvcc_crash-hvcc:
	refused $@ $^ '`+` (object 9): is connected to its own inlet (outlet 0 -> inlet 1): hvcc fails at generation on a control self-connection, so it is not supported'

j5x_selfcold_hvcc_crash-libpd j5x_selfcold_hvcc_crash-pdlang:
	compiles $@ $^

# message boxes and sends
e02_remote_from_outlet1-hvcc:
	refused $@ $^ '`msg` (object 2): a message box with `;` remote messages fed from outlet 1 of object 1: hvcc re-wires its remote parts from OUTLET 0 of that object (pd2hv __create_send_recv); not supported'

e02_remote_from_outlet1-libpd e02_remote_from_outlet1-pdlang:
	compiles $@ $^

e04_send_right_inlet-hvcc:
	refused $@ $^ '`s` (object 2): a connection into the right inlet of a control send is not supported (hvcc: a name should be given)'

e04_send_right_inlet-libpd e04_send_right_inlet-pdlang:
	compiles $@ $^

e05_remote_in_subpatch-hvcc:
	refused $@ $^ '`msg` (object 1): a message box with `;` remote messages inside a sub-patch is not supported (hvcc wires its remote parts from the sub-patch'"'"'s own upstream objects)'

e05_remote_in_subpatch-libpd e05_remote_in_subpatch-pdlang:
	compiles $@ $^

e06_recv_priority_arg-hvcc:
	refused $@ $^ '`r` (object 2): a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a receiver priority) is not supported'

e06_recv_priority_arg-libpd e06_recv_priority_arg-pdlang:
	compiles $@ $^

e08_edge_into_receive-hvcc:
	refused $@ $^ '`r` (object 3): a connection into a control receive (setting its name) is not supported'

e08_edge_into_receive-libpd e08_edge_into_receive-pdlang:
	compiles $@ $^

# control maths
e02_unop_creation_arg-hvcc:
	refused $@ $^ '`sqrt` (object 2): a control unop takes no creation arg in hvcc (its libs/pd abstraction has no `$$1`), so one is not supported'

e02_unop_creation_arg-libpd e02_unop_creation_arg-pdlang:
	compiles $@ $^

e04_mod_int_k_zero-hvcc:
	refused $@ $^ '`mod` (object 2): `mod 0.5`: `(int) 0.5` is 0, so `(int) f % (int) k` divides by zero in C (hvcc only tests `k == 0.0f`)'

e04_mod_int_k_zero-libpd e04_mod_int_k_zero-pdlang:
	compiles $@ $^

e05_shl_count_32-hvcc:
	refused $@ $^ '`<<` (object 2): the shift count `(int) 32` = 32 is outside 0..31: undefined in C (x86 / wasm mask it, ARM does not)'

e05_shl_count_32-libpd e05_shl_count_32-pdlang:
	refused $@ $^ '`<<` (object 2): the shift count `(int) 32` = 32 is outside 0..31: undefined in C (x86 / wasm mask it, ARM does not)'

e06_max_signed_zero-hvcc:
	refused $@ $^ '`max` (object 2): `fmaxf(-0, 0)` of a +0 / -0 pair is libm-defined (glibc and musl differ)'

e06_max_signed_zero-libpd e06_max_signed_zero-pdlang:
	compiles $@ $^

e07_bimod_int_overflow-hvcc:
	refused $@ $^ '`%` (object 2): `-2147483648 % -1` overflows int in C'

e07_bimod_int_overflow-libpd e07_bimod_int_overflow-pdlang:
	refused $@ $^ '`%` (object 2): `-2147483648 % -1` overflows int in C'

e08_unop_nan-hvcc:
	refused $@ $^ '`sin` (object 2): the control unop result Sin(inf) is NaN: its sign / payload is target-defined'

e08_unop_nan-libpd e08_unop_nan-pdlang:
	refused $@ $^ '`sin` (object 2): the control unop result Sin(inf) is NaN: its sign / payload is target-defined'

e10_unop_inlet1-hvcc:
	refused $@ $^ '`abs` (object 2): a control unop has one inlet in hvcc (no inlet 1)'

e10_unop_inlet1-libpd e10_unop_inlet1-pdlang:
	compiles $@ $^

e11_shr_negative_count-hvcc:
	refused $@ $^ '`>>` (object 2): the shift count `(int) -1` = -1 is outside 0..31: undefined in C (x86 / wasm mask it, ARM does not)'

e11_shr_negative_count-libpd e11_shr_negative_count-pdlang:
	refused $@ $^ '`>>` (object 2): the shift count `(int) -1` = -1 is outside 0..31: undefined in C (x86 / wasm mask it, ARM does not)'

e13_mod_left_int_ub-hvcc:
	refused $@ $^ '`mod` (object 2): `(int) 3000000000` (the mod left operand) is undefined in C'

e13_mod_left_int_ub-libpd e13_mod_left_int_ub-pdlang:
	refused $@ $^ '`mod` (object 2): `(int) 3000000000` (the mod left operand) is undefined in C'

# control values
e02_symbol_into_f-hvcc:
	refused $@ $^ '`f` (object 2): a symbol into `f` / `float` (hvcc stores the symbol'"'"'s hash and outputs that number) is not supported'

e02_symbol_into_f-libpd e02_symbol_into_f-pdlang:
	compiles $@ $^

e03_symbol_into_pack-hvcc:
	refused $@ $^ '`pack` (object 2): a symbol into `pack` (hvcc stores a hash, or reads element 1 of the message) is not supported'

e03_symbol_into_pack-libpd e03_symbol_into_pack-pdlang:
	compiles $@ $^

e04_sel_no_args-hvcc:
	refused $@ $^ '`sel` (object 2): `sel` needs at least one argument (hvcc: "At least one argument is required.")'

e04_sel_no_args-libpd e04_sel_no_args-pdlang:
	compiles $@ $^

e05_sel_duplicate_hash-hvcc:
	refused $@ $^ '`sel` (object 2): `sel` has two cases with the same hash (hvcc: "All arguments ... must be unique", or a duplicate C `case` label)'

e05_sel_duplicate_hash-libpd e05_sel_duplicate_hash-pdlang:
	compiles $@ $^

e06_route_underscore_case-hvcc:
	refused $@ $^ '`route` (object 2): `route` case `1_0`: Python'"'"'s float() reads it as a number but pdlang does not (digit underscores), so its hash is not verified'

e06_route_underscore_case-libpd e06_route_underscore_case-pdlang:
	refused $@ $^ '`route` (object 2): `route` case `1_0`: Python'"'"'s float() reads it as a number but pdlang does not (digit underscores), so its hash is not verified'

e07_lone_symbol_into_route-hvcc:
	refused $@ $^ '`route` (object 2): a lone `symbol` atom into `sel` / `route` / `swap`: hvcc reads element 1 of a 1-element message (past its end: undefined)'

e07_lone_symbol_into_route-libpd e07_lone_symbol_into_route-pdlang:
	compiles $@ $^

e08_unpack_no_args-hvcc:
	refused $@ $^ '`unpack` (object 2): `unpack` needs at least one argument (hvcc: "Unpack requires at least one argument.")'

e08_unpack_no_args-libpd e08_unpack_no_args-pdlang:
	compiles $@ $^

e09_pack_bad_arg-hvcc:
	refused $@ $^ '`pack` (object 2): `pack` argument 1 is not supported (hvcc: ERROR_PACK_FLOAT_ARGUMENTS)'

e09_pack_bad_arg-libpd e09_pack_bad_arg-pdlang:
	compiles $@ $^

e10_abs_symbol_arg-hvcc:
	refused $@ $^ '`int` (object 2): `int` creation arg 1 is not a finite number (hvcc'"'"'s `@hv_arg` is a float)'

e10_abs_symbol_arg-libpd e10_abs_symbol_arg-pdlang:
	refused $@ $^ '`int` (object 2): `int` creation arg 1 is not a number: vanilla Pd does not create the box (its creation arguments are floats: Pd posts "bad arguments for message ..." and "... couldn'"'"'t create", src/m_class.c `pd_typedmess`)'

e11_abs_extra_arg-hvcc:
	refused $@ $^ '`mtof` (object 2): `mtof` takes at most 0 creation arg(s) in hvcc'"'"'s libs/pd abstraction (extra args are not verified)'

e11_abs_extra_arg-libpd e11_abs_extra_arg-pdlang:
	compiles $@ $^

e12_sel_nonfinite_case-hvcc:
	refused $@ $^ '`sel` (object 2): a non-finite `sel` case `inf` (inf / nan text, or beyond binary32) is not supported (not verified against hvcc)'

e12_sel_nonfinite_case-libpd e12_sel_nonfinite_case-pdlang:
	compiles $@ $^

e13_pack_no_inlet-hvcc:
	refused $@ $^ '`pack` (object 2): has no inlet 2 in hvcc'

e13_pack_no_inlet-libpd e13_pack_no_inlet-pdlang:
	compiles $@ $^

# lists
e02_list_unknown_type-hvcc:
	refused $@ $^ '`list` (object 2): `list fromsymbol`: hvcc'"'"'s `__list` has no type `fromsymbol` (its types: append prepend split store trim length), so it is not supported'

e02_list_unknown_type-libpd e02_list_unknown_type-pdlang:
	refused $@ $^ '`list` (object 2): `list fromsymbol`: a message other than a symbol, or a list led by one (vanilla Pd posts "list fromsymbol: no method for '"'"'float'"'"'"), is not modelled by the static loadbang schedule'

e03_list_numeric_first_arg-hvcc:
	refused $@ $^ '`list` (object 2): `list 3`: hvcc'"'"'s `__list` has no type `3` (its types: append prepend split store trim length), so it is not supported'

e03_list_numeric_first_arg-libpd e03_list_numeric_first_arg-pdlang:
	compiles $@ $^

e04_list_split_creation_arg-hvcc:
	refused $@ $^ '`list` (object 2): `list split` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'

e04_list_split_creation_arg-libpd e04_list_split_creation_arg-pdlang:
	compiles $@ $^

e06_store_insert_uaf-hvcc:
	refused $@ $^ '`list` (object 23): `list store`: `insert` rebuilds the stored list while it keeps a symbol copied in by the right inlet: hvcc frees the old buffer that symbol'"'"'s string lives in (use-after-free; measured: emcc hvcc prints garbage), so it is not supported'

e06_store_insert_uaf-libpd e06_store_insert_uaf-pdlang:
	compiles $@ $^

e07_list_reentrant-hvcc:
	refused $@ $^ '`list` (object 2): `list append` receives a message while its own output is still being propagated (a feedback path): hvcc'"'"'s outgoing message may point into the stored list it is about to replace (use-after-free), so it is not supported'

e07_list_reentrant-libpd e07_list_reentrant-pdlang:
	compiles $@ $^

e08_split_point_symbol-hvcc:
	refused $@ $^ '`list` (object 4): `list split`: the split point: hvcc reads a symbol element of the message as a float (its pointer bits, target-dependent), so it is not supported'

e08_split_point_symbol-libpd e08_split_point_symbol-pdlang:
	compiles $@ $^

e09_store_get_no_index-hvcc:
	refused $@ $^ '`list` (object 4): `list store`: the `get` index: hvcc reads element 1 of a 1-element message, past its end (undefined), so it is not supported'

e09_store_get_no_index-libpd e09_store_get_no_index-pdlang:
	compiles $@ $^

e10_store_set_negative_index-hvcc:
	refused $@ $^ '`list` (object 5): `list store`: `set` at index -1: hvcc writes before the start of the stored list (undefined), so it is not supported'

e10_store_set_negative_index-libpd e10_store_set_negative_index-pdlang:
	compiles $@ $^

e11_pack_symbol_from_list-hvcc:
	refused $@ $^ '`pack` (object 5): a symbol into a `pack` `s` slot that may come from a list object'"'"'s buffer (hvcc stores only the pointer; that buffer can be freed later) is not supported'

e11_pack_symbol_from_list-libpd e11_pack_symbol_from_list-pdlang:
	compiles $@ $^

e12_store_set_fed_by_list-hvcc:
	refused $@ $^ '`list` (object 6): `list store`: `set` stores a symbol that may come from another list object'"'"'s buffer (hvcc copies only the pointer; that buffer can be freed later), so it is not supported'

e12_store_set_fed_by_list-libpd e12_store_set_fed_by_list-pdlang:
	compiles $@ $^

e14_split_point_int_overflow-hvcc:
	refused $@ $^ '`list` (object 4): `list split`: the split point: `(int) 3000000000` is undefined in C, so it is not supported'

e14_split_point_int_overflow-libpd e14_split_point_int_overflow-pdlang:
	refused $@ $^ '`list` (object 4): `list split`: the split point: `(int) 3000000000` is undefined in C, so it is not supported'

# timed control
r06_ts_2pow32-hvcc:
	refused $@ $^ '`del` (object 1): a timed message whose timestamp can reach 2^32 samples (hvcc'"'"'s 32-bit sample timestamps wrap) is not supported'

r06_ts_2pow32-libpd r06_ts_2pow32-pdlang:
	compiles $@ $^

r07_timer_into_binop-hvcc:
	refused $@ $^ '`timer` (object 3): a `timer` output that reaches anything but a `print` inlet directly is not lowered (its value is computed at init from the run-time sample rate)'

r07_timer_into_binop-libpd r07_timer_into_binop-pdlang:
	refused $@ $^ '`timer` (object 3): a `timer` output that reaches anything but a `print` inlet directly is not lowered (its value is computed at init from the run-time sample rate)'

r08_timer_arg-hvcc:
	refused $@ $^ '`timer` (object 3): a `timer` creation arg is dropped by hvcc (libs/pd/timer.pd has no `$$1`): not verified, so it is not supported'

r08_timer_arg-libpd r08_timer_arg-pdlang:
	compiles $@ $^

r09_pipe_two_args-hvcc:
	refused $@ $^ '`pipe` (object 2): a `pipe` with more than one creation arg (Pd'"'"'s typed pipe; hvcc'"'"'s libs/pd/pipe.pd keeps only `$$1`) is not supported'

r09_pipe_two_args-libpd r09_pipe_two_args-pdlang:
	refused $@ $^ '`pipe` (object 2): a `pipe` with more than one creation arg is not built on the timed schedule in libpd / pdlang mode (vanilla Pd'"'"'s `pipe` takes its last arg as the delay and each arg before it as one slot with an outlet of its own: a float, or `s` / `p` for a symbol / pointer)'

r10_del_overflow_inf-hvcc:
	refused $@ $^ '`del` (object 1): a non-finite delay time on the timed path (hvcc'"'"'s conversion of it to a sample count is undefined) is not supported'

r10_del_overflow_inf-libpd r10_del_overflow_inf-pdlang:
	compiles $@ $^

# the run-time control queue
q46_r01_metro_period_2pow32-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `metro` (object 1): a delay period whose sample count is not representable as hvcc'"'"'s 32-bit unsigned sample count for some sample rate <= 192 kHz (hvcc'"'"'s conversion is undefined there)'

q46_r01_metro_period_2pow32-libpd q46_r01_metro_period_2pow32-pdlang:
	refused $@ $^ '`metro` (object 1): needs the run-time control queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `metro` (object 1): a delay period whose sample count is not representable as hvcc'"'"'s 32-bit unsigned sample count for some sample rate <= 192 kHz (hvcc'"'"'s conversion is undefined there)'

q46_r04_remote_send_from_metro-hvcc:
	refused $@ $^ '`msg` (object 2): a `;` remote send on the run-time control queue path is not lowered'

q46_r04_remote_send_from_metro-libpd q46_r04_remote_send_from_metro-pdlang:
	compiles $@ $^

q46_r07_symbol_into_f-hvcc:
	refused $@ $^ '`f` (object 3): a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue'

q46_r07_symbol_into_f-libpd q46_r07_symbol_into_f-pdlang:
	compiles $@ $^

q46_r08_metro_unit_args-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `metro` (object 1): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `metro` takes at most 1 creation arg(s) in hvcc'"'"'s libs/pd/metro.pd'

q46_r08_metro_unit_args-libpd q46_r08_metro_unit_args-pdlang:
	compiles $@ $^

# libs/pd abstractions
m47_r02_random_seed_negative-hvcc:
	refused $@ $^ '`random` (object 3): a `random` seed whose conversion to hvcc'"'"'s 32-bit unsigned state is undefined in C (NaN, or not in (-1, 2^32)), so it is not supported'

m47_r02_random_seed_negative-libpd m47_r02_random_seed_negative-pdlang:
	compiles $@ $^

m47_r03_random_seed_2pow32-hvcc:
	refused $@ $^ '`random` (object 3): a `random` seed whose conversion to hvcc'"'"'s 32-bit unsigned state is undefined in C (NaN, or not in (-1, 2^32)), so it is not supported'

m47_r03_random_seed_2pow32-libpd m47_r03_random_seed_2pow32-pdlang:
	compiles $@ $^

m47_r05_lib_loadbang_tie-hvcc:
	refused $@ $^ '`makenote` (object 1): its libs/pd abstraction has a loadbang at the same canvas depth as the patch'"'"'s own loadbang: hvcc orders the two by pd2hv'"'"'s receiver instance counter (PdReceiveObject priority `depth * 1000 - instance`), which pdlang does not model, so it is not supported'

m47_r05_lib_loadbang_tie-libpd m47_r05_lib_loadbang_tie-pdlang:
	compiles $@ $^

m47_r06_top_level_outlet_sig-hvcc:
	refused $@ $^ '`outlet~` (object 2): top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)'

m47_r06_top_level_outlet_sig-libpd m47_r06_top_level_outlet_sig-pdlang:
	refused $@ $^ '`outlet~` (object 2): an `inlet~` / `outlet~` on the top-level patch is not lowered by pdlang: in Pd no parent patch feeds or reads it (the patch'"'"'s audio goes through `adc~` and `dac~`)'

m47_r07_extern_event_capitals-hvcc:
	refused $@ $^ 'conflicting input event names `Go` and `gO` (extern names become capitalised enums; capital letters may not be the only difference): hvcc rejects it too'

m47_r07_extern_event_capitals-libpd m47_r07_extern_event_capitals-pdlang:
	refused $@ $^ 'conflicting input event names `Go` and `gO` (extern names become capitalised enums; capital letters may not be the only difference): hvcc rejects it too'

m47_r08_trigger_cast_x-hvcc:
	refused $@ $^ '`t` (object 1): trigger cast `x` is not supported (only a, b, f): hvcc rejects it too (ERROR_TRIGGER_ABFS: only a, f, s, b)'

m47_r08_trigger_cast_x-libpd m47_r08_trigger_cast_x-pdlang:
	refused $@ $^ '`t` (object 1): trigger cast `x` is not supported (vanilla Pd posts "trigger: x: bad type" when it creates the box and makes that outlet a float outlet; only a, b, f, l, s)'

# unknown and unlowered boxes
s48_r02_unknown_after_working_chain-hvcc:
	refused $@ $^ 'unknown object class '"'"'foo~'"'"''

s48_r02_unknown_after_working_chain-libpd s48_r02_unknown_after_working_chain-pdlang:
	refused $@ $^ 'unknown object class '"'"'foo~'"'"''

s48_r07_connected_declare_box-hvcc:
	refused $@ $^ '`declare` (object 2): class `declare` is not lowered by pdlang except as an unconnected box (output-neutral in hvcc)'

s48_r07_connected_declare_box-libpd s48_r07_connected_declare_box-pdlang:
	compiles $@ $^

s48_r08_print_label_quote-hvcc:
	refused $@ $^ '`print` (object 2): print label `a"b` (a `$$`, backslash or quote in the label) is not supported'

s48_r08_print_label_quote-libpd s48_r08_print_label_quote-pdlang:
	refused $@ $^ '`print` (object 2): print label `a"b` (a `$$`, backslash or quote in the label) is not supported'

# loadbang and __hv_init
p85_hv14-hvcc:
	refused $@ $^ '`s` (object 4): a send to `__hv_init` (an `s` / `send` fed by a message, or a `;` part of a message box) makes every loadbang and every `r __hv_init` of the patch (and of hvcc'"'"'s libs/pd abstractions) fire again: hvcc'"'"'s init receivers all share that name. This is not modelled, so it is not supported'

p85_hv14-libpd p85_hv14-pdlang:
	compiles $@ $^

p85_hv19-hvcc:
	refused $@ $^ '`msg` (object 3): a send to `__hv_init` (an `s` / `send` fed by a message, or a `;` part of a message box) makes every loadbang and every `r __hv_init` of the patch (and of hvcc'"'"'s libs/pd abstractions) fire again: hvcc'"'"'s init receivers all share that name. This is not modelled, so it is not supported'

p85_hv19-libpd p85_hv19-pdlang:
	compiles $@ $^

p85_hv16-hvcc:
	refused $@ $^ '`r` (object 0): an extern `__hv_init` receiver (`@hv_param` / `@hv_event` / `@raw` / `@owl`: the init receiver as a host parameter) is not supported'

p85_hv16-libpd p85_hv16-pdlang:
	compiles $@ $^

p85_hv20-hvcc:
	refused $@ $^ '`tgl` (object 0): a GUI object with the receive name `__hv_init`: pd2hv builds its [receive] at the END of the canvas (its instance number is then not its place in the file), so its place in hvcc'"'"'s init order is not modelled; not supported'

p85_hv20-libpd p85_hv20-pdlang:
	compiles $@ $^

p85_lb26-hvcc:
	refused $@ $^ '`loadbang` (object 2): an explicit `__hv_init` receiver priority (a loadbang / `r __hv_init` creation arg) inside the range hvcc'"'"'s computed priority `depth * 1000 - instance` of another init receiver can take: their order then depends on pd2hv'"'"'s global receive instance counter, which pdlang does not reproduce exactly, so it is not supported'

p85_lb26-libpd p85_lb26-pdlang:
	compiles $@ $^

p85_lb28-hvcc:
	refused $@ $^ '`loadbang` (object 0): an explicit `__hv_init` receiver priority (a loadbang / `r __hv_init` creation arg) inside the range hvcc'"'"'s computed priority `depth * 1000 - instance` of another init receiver can take: their order then depends on pd2hv'"'"'s global receive instance counter, which pdlang does not reproduce exactly, so it is not supported'

p85_lb28-libpd p85_lb28-pdlang:
	compiles $@ $^

# control values
r49_02_symbol_word_arg-hvcc:
	refused $@ $^ '`symbol` (object 1): a `symbol` whose creation arg is a symbol: hvcc'"'"'s `__var` stores it as a hash and outputs that hash, which pdlang does not lower, so it is not supported (a numeric arg is lowered)'

r49_02_symbol_word_arg-libpd r49_02_symbol_word_arg-pdlang:
	compiles $@ $^

# control tables
r50_01_two_tables_one_name-hvcc:
	refused $@ $^ '`table` (object 3): control table `tt`: a second table of the same name (tables are one public namespace; hv2ir LocalVars.register_object raises "already exists, and the new object is static or unique"); hvcc rejects it too'

r50_01_two_tables_one_name-libpd r50_01_two_tables_one_name-pdlang:
	refused $@ $^ '`table` (object 3): control table `tt`: a second table of the same name (tables are one public namespace; hv2ir LocalVars.register_object raises "already exists, and the new object is static or unique"); hvcc rejects it too'

r50_02_extern_name_not_word-hvcc:
	refused $@ $^ '`table` (object 2): control table `a-b`: an `@hv_table` name may only hold letters, digits and `_` (HLangTable: "Table names may only contain alphanumeric characters or underscore"); hvcc rejects it too'

r50_02_extern_name_not_word-libpd r50_02_extern_name_not_word-pdlang:
	refused $@ $^ '`table` (object 2): control table `a-b`: an `@hv_table` name may only hold letters, digits and `_` (HLangTable: "Table names may only contain alphanumeric characters or underscore"); hvcc rejects it too'

r50_03_array_value_inf-hvcc:
	refused $@ $^ 'control table `ai`: the `#A` value `inf` is not finite (hvcc writes `{float(v)}f` into its C, which does not compile)'

r50_03_array_value_inf-libpd r50_03_array_value_inf-pdlang:
	refused $@ $^ 'control table `ai`: the `#A` value `inf` is not a finite number: vanilla Pd stores 0 for a word such as `inf` or `nan` and an infinity for a number past the float range, which pdlang'"'"'s control tables do not take'

r50_04_tabwrite_past_end_after_set-hvcc:
	refused $@ $^ '`tabwrite` (object 9): control table: a write at index 4 of `w2` (2 floats) after a `set`: hvcc writes past the end of the table'"'"'s buffer (its index was checked against the previous table)'

r50_04_tabwrite_past_end_after_set-libpd r50_04_tabwrite_past_end_after_set-pdlang:
	compiles $@ $^

r50_05_table_size_fraction-hvcc:
	refused $@ $^ '`table` (object 2): control table `tf`: a `table` size that is not a non-negative integer is not supported (hvcc'"'"'s `int()` reading not verified)'

r50_05_table_size_fraction-libpd r50_05_table_size_fraction-pdlang:
	compiles $@ $^

r50_06_table_numeric_name-hvcc:
	refused $@ $^ '`table` (object 2): control table: a numeric `table` name is not supported (hvcc'"'"'s reading not verified)'

r50_06_table_numeric_name-libpd r50_06_table_numeric_name-pdlang:
	refused $@ $^ '`table` (object 2): control table: a numeric `table` name is not supported (vanilla Pd does not create a `table` whose name is a nonzero number: its name argument is a symbol, src/m_class.c `pd_typedmess`)'

r50_08_table_too_long-hvcc:
	refused $@ $^ '`table` (object 2): control table `tl`: 1048577 floats is more than the 1048576 pdlang lowers'

r50_08_table_too_long-libpd r50_08_table_too_long-pdlang:
	refused $@ $^ '`table` (object 2): control table `tl`: 1048577 floats is more than the 1048576 pdlang lowers'

r50_09_tabwrite_index_u32_overflow-hvcc:
	refused $@ $^ '`tabwrite` (object 5): control table: index 5000000000 is 2^32 or more (hvcc'"'"'s conversion of such an index to an unsigned 32-bit integer is undefined)'

r50_09_tabwrite_index_u32_overflow-libpd r50_09_tabwrite_index_u32_overflow-pdlang:
	compiles $@ $^

# GUI boxes
r51_01_gui_recv_shared_with_r-hvcc:
	refused $@ $^ '`hsl` (object 3): runtime / host input is outside the static loadbang schedule'

r51_01_gui_recv_shared_with_r-libpd r51_01_gui_recv_shared_with_r-pdlang:
	refused $@ $^ '`hsl` (object 3): runtime / host input is outside the static loadbang schedule'

r51_02_gui_send_eq_recv-hvcc:
	refused $@ $^ '`hsl` (object 3): runtime / host input is outside the static loadbang schedule'

r51_02_gui_send_eq_recv-libpd r51_02_gui_send_eq_recv-pdlang:
	compiles $@ $^

r51_03_floatatom_numeric_send-hvcc:
	refused $@ $^ '`floatatom` (object 2): a GUI atom is runtime / host input'

r51_03_floatatom_numeric_send-libpd r51_03_floatatom_numeric_send-pdlang:
	refused $@ $^ '`floatatom` (object 2): a GUI atom is runtime / host input'

# list store sends and host receives
r52_01_ls_send_float_name-hvcc:
	refused $@ $^ '`list` (object 4): `list store`: a `list store` `send` whose name element is not a symbol (hvcc hashes a symbol; any other atom gives hash 0) is not supported'

r52_01_ls_send_float_name-libpd r52_01_ls_send_float_name-pdlang:
	compiles $@ $^

r52_02_ls_send_recv_not_print-hvcc:
	refused $@ $^ '`r` (object 6): a receive reached by `list store` `send` (delivered through hvcc'"'"'s input queue at the start of the NEXT process() call, stamped with the current call'"'"'s start) must connect only to `print` inlets: any other object would run at a host-block-dependent time, which pdlang does not model'

r52_02_ls_send_recv_not_print-libpd r52_02_ls_send_recv_not_print-pdlang:
	compiles $@ $^

r52_03_symbol_hash_append-hvcc:
	refused $@ $^ '`symbol` (object 2): a `symbol` whose creation arg is a symbol: hvcc'"'"'s `__var` stores it as a hash and outputs that hash, which pdlang does not lower, so it is not supported (a numeric arg is lowered)'

r52_03_symbol_hash_append-libpd r52_03_symbol_hash_append-pdlang:
	refused $@ $^ '`symbol` (object 2): a `symbol` whose creation arg is a symbol, into a `list store` message: vanilla Pd outputs the word itself (the `list store` then outputs `symbol <word>`), but pdlang stores it as a hash, which it lowers only as a `list store` `send` name, so it is not supported'

r52_04_ls_send_from_metro-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history)'

r52_04_ls_send_from_metro-libpd r52_04_ls_send_from_metro-pdlang:
	compiles $@ $^

# signal to control
r53_02_snapshot_into_binop-hvcc:
	refused $@ $^ '`snapshot~` (object 3): a `snapshot~` output that reaches anything but a `print` inlet directly: its value is a run-time signal sample (like `timer`'"'"'s)'

r53_02_snapshot_into_binop-libpd r53_02_snapshot_into_binop-pdlang:
	refused $@ $^ '`snapshot~` (object 3): a `snapshot~` output that reaches anything but a `print` inlet directly: its value is a run-time signal sample (like `timer`'"'"'s)'

r53_03_threshold_into_float-hvcc:
	refused $@ $^ '`threshold~` (object 1): a `threshold~` output that reaches anything but `print` (directly or through a `bng`): its bangs are run-time signal events'

r53_03_threshold_into_float-libpd r53_03_threshold_into_float-pdlang:
	compiles $@ $^

r53_04_snapshot_arg-hvcc:
	refused $@ $^ '`snapshot~` (object 2): creation args of a signal -> control object that hvcc'"'"'s libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most four numbers)'

r53_04_snapshot_arg-libpd r53_04_snapshot_arg-pdlang:
	compiles $@ $^

r53_05_threshold_deb_overflow-hvcc:
	refused $@ $^ '`threshold~` (object 1): a `threshold~` dead time whose `(int)(ms * sr / 1000)` overflows an int at some sample rate <= 192 kHz (C undefined behaviour in hvcc)'

r53_05_threshold_deb_overflow-libpd r53_05_threshold_deb_overflow-pdlang:
	compiles $@ $^

r53_06_signal_into_threshold_right-hvcc:
	refused $@ $^ '`threshold~` (object 2): a signal into a signal -> control object inlet other than its left (signal) inlet'

r53_06_signal_into_threshold_right-libpd r53_06_signal_into_threshold_right-pdlang:
	refused $@ $^ '`threshold~` (object 2): a signal into a signal -> control object inlet other than its left (signal) inlet'

r53_07_snapshot_signal_fanin-hvcc:
	refused $@ $^ 'object 4 inlet 0 has 2 signal connections: a signal fan-in into a signal -> control object is not verified (Pd sums the signals into its inlet; pdlang lowers this object from one signal connection only)'

r53_07_snapshot_signal_fanin-libpd r53_07_snapshot_signal_fanin-pdlang:
	refused $@ $^ 'object 4 inlet 0 has 2 signal connections: a signal fan-in into a signal -> control object is not verified (Pd sums the signals into its inlet; pdlang lowers this object from one signal connection only)'

r53_08_inlet_tilde_no_signal_outlet0-hvcc:
	refused $@ $^ '`inlet~` (object 0): a message into a sub-patch `inlet~` that has no signal connection while its left outlet is connected: whether hvcc sends the message there is not modelled'

r53_08_inlet_tilde_no_signal_outlet0-libpd r53_08_inlet_tilde_no_signal_outlet0-pdlang:
	refused $@ $^ '`inlet~` (object 0): a message into a sub-patch `inlet~` that has no signal connection while its left outlet is connected: vanilla Pd'"'"'s `inlet~` passes the message out of its right outlet, a sub-patch shape pdlang does not build in libpd / pdlang mode'

# MIDI
r54_03_ctlin_symbol_arg-hvcc:
	refused $@ $^ '`ctlin` (object 0): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: creation arg 1 of `ctlin` is not a finite number (pd2hv substitutes it as text into `\$$k`; only numbers are verified)'

r54_03_ctlin_symbol_arg-libpd r54_03_ctlin_symbol_arg-pdlang:
	compiles $@ $^

r55_03_ctlout_extra_arg-hvcc:
	refused $@ $^ '`ctlout` (object 1): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `ctlout` takes at most 2 creation arg(s) in hvcc'"'"'s libs/pd/ctlout.pd'

r55_03_ctlout_extra_arg-libpd r55_03_ctlout_extra_arg-pdlang:
	refused $@ $^ '`ctlout` (object 1): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `ctlout` takes at most 2 creation arg(s) in hvcc'"'"'s libs/pd/ctlout.pd'

r55_04_float_into_extern_noteout-hvcc:
	refused $@ $^ '`s` (object 2): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (hvcc'"'"'s send hook reads the floats at fixed places: a shorter message stops hvcc'"'"'s run; a symbol or a mixed message cannot be passed, `pdlang_host_send` gives the host floats only)'

r55_04_float_into_extern_noteout-libpd r55_04_float_into_extern_noteout-pdlang:
	refused $@ $^ '`s` (object 2): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (pdlang'"'"'s host output, `pdlang_host_send`, passes the host the MIDI message'"'"'s floats only; in Pd the box is a plain `send` to that name)'

# cyclone signal objects
r56_02_nested_second_snapshot-hvcc:
	refused $@ $^ '`snapshot~` (object 2): more than one `snapshot~` / more than one `threshold~` in a patch: the order of their outputs within one sample follows hvcc'"'"'s signal-function order, which pdlang does not model'

r56_02_nested_second_snapshot-libpd r56_02_nested_second_snapshot-pdlang:
	refused $@ $^ '`snapshot~` (object 2): more than one `snapshot~` (one of them in a sub-patch) / more than one `threshold~` in a patch: a vanilla Pd `snapshot~`, when banged, outputs at once the last sample of the previous DSP block, in message order, and a `threshold~` outputs from a clock its DSP routine sets; pdlang does not model the order of their outputs within one sample in such a patch'

r56_03_lessthan_arg_and_signal_right-hvcc:
	refused $@ $^ 'lessthan~ (object 3) has a scalar arg 3 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

r56_03_lessthan_arg_and_signal_right-libpd r56_03_lessthan_arg_and_signal_right-pdlang:
	refused $@ $^ 'lessthan~ (object 3) has a scalar arg 3 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

r57_01_sinx_with_arg-hvcc:
	refused $@ $^ '`cyclone/sinx~` (object 3) has creation args: hvcc'"'"'s libs/cyclone/sinx~.pd body reads none, which pdlang does not model'

r57_01_sinx_with_arg-libpd r57_01_sinx_with_arg-pdlang:
	refused $@ $^ '`cyclone/sinx~` (object 3) has creation args: hvcc'"'"'s libs/cyclone/sinx~.pd body reads none, which pdlang does not model'

r57_02_atan2_right_unconnected-hvcc:
	refused $@ $^ '`cyclone/atan2~` (object 3) has no signal into inlet 1: hvcc feeds its zero buffer to that libs/cyclone/atan2~.pd inlet~, which pdlang does not model'

r57_02_atan2_right_unconnected-libpd r57_02_atan2_right_unconnected-pdlang:
	refused $@ $^ '`cyclone/atan2~` (object 3) has no signal into inlet 1: hvcc feeds its zero buffer to that libs/cyclone/atan2~.pd inlet~, which pdlang does not model'

# host parameters
r58_02_conflicting_attrs-hvcc:
	refused $@ $^ '`r` (object 1): conflicting min/max/default values for parameter `X`: hvcc rejects it too'

r58_02_conflicting_attrs-libpd r58_02_conflicting_attrs-pdlang:
	refused $@ $^ '`r` (object 1): conflicting min/max/default values for parameter `X`: hvcc rejects it too'

r58_03_default_above_max-hvcc:
	refused $@ $^ '`r` (object 0): default parameter value is greater than the maximum (2 > 1; "Receiver will not be exported", an ERROR): hvcc rejects it too'

r58_03_default_above_max-libpd r58_03_default_above_max-pdlang:
	refused $@ $^ '`r` (object 0): default parameter value is greater than the maximum (2 > 1; "Receiver will not be exported", an ERROR): hvcc rejects it too'

r58_04_symbol_into_param_send-hvcc:
	refused $@ $^ '`s` (object 2): a message into an extern parameter send (`s <name> @hv_param` / `@hv_event` / `@raw` / `@owl`) that is not 1..=4 floats or a bang is not lowered (`pdlang_host_send` passes floats; hvcc'"'"'s send hook gets any message)'

r58_04_symbol_into_param_send-libpd r58_04_symbol_into_param_send-pdlang:
	refused $@ $^ '`s` (object 2): a message into an extern parameter send (`s <name> @hv_param` / `@hv_event` / `@raw` / `@owl`) that is not 1..=4 floats or a bang is not lowered (pdlang'"'"'s host output, `pdlang_host_send`, passes floats only; in Pd the box is a plain `send` of the message to that name)'

r58_05_raw_order_dependent-hvcc:
	refused $@ $^ '`r` (object 0): this host parameter declaration is not lowered: `min` set both by `@raw`'"'"'s numbers and by `@raw_min` (hvcc'"'"'s result depends on Python'"'"'s set iteration order)'

r58_05_raw_order_dependent-libpd r58_05_raw_order_dependent-pdlang:
	refused $@ $^ '`r` (object 0): this host parameter declaration is not lowered: `min` set both by `@raw`'"'"'s numbers and by `@raw_min` (pdlang does not choose between two values given for one host parameter attribute; in Pd the box is a plain `receive` / `send` that ignores its further arguments)'

r58_06_nonnumeric_min-hvcc:
	refused $@ $^ '`r` (object 0): this host parameter declaration is not lowered: a non-numeric min / max / default `lo` (hvcc warns "must be numbers" and keeps the values read so far; hvcc accepts it)'

r58_06_nonnumeric_min-libpd r58_06_nonnumeric_min-pdlang:
	refused $@ $^ '`r` (object 0): this host parameter declaration is not lowered: a non-numeric min / max / default `lo` (pdlang reads a host parameter'"'"'s min / max / default as numbers only; in Pd the box is a plain `receive` / `send` that ignores its further arguments)'

r58_07_owl_min_missing_value-hvcc:
	refused $@ $^ '`r` (object 0): `@raw_min` annotation is missing its value (a PdRawException, an ERROR): hvcc rejects it too'

r58_07_owl_min_missing_value-libpd r58_07_owl_min_missing_value-pdlang:
	refused $@ $^ '`r` (object 0): `@raw_min` annotation is missing its value (a PdRawException, an ERROR): hvcc rejects it too'

r58_08_bad_name-hvcc:
	refused $@ $^ '`r` (object 0): parameter and event names may only contain alphanumeric characters or underscore: `a-b`: hvcc rejects it too'

r58_08_bad_name-libpd r58_08_bad_name-pdlang:
	refused $@ $^ '`r` (object 0): parameter and event names may only contain alphanumeric characters or underscore: `a-b`: hvcc rejects it too'

r58_09_conflicting_kinds-hvcc:
	refused $@ $^ '`r` (object 0): parameter `X` has conflicting extern types (param != event): hvcc rejects it too'

r58_09_conflicting_kinds-libpd r58_09_conflicting_kinds-pdlang:
	refused $@ $^ '`r` (object 0): parameter `X` has conflicting extern types (param != event): hvcc rejects it too'

r59_04_param_mixed_inlet-hvcc:
	refused $@ $^ '`*~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

r59_04_param_mixed_inlet-libpd r59_04_param_mixed_inlet-pdlang:
	compiles $@ $^

# the static control schedule
p61b_adc_var_binop-hvcc:
	refused $@ $^ '`print` (object 6): a `print` reached from a scheduled del bang is not supported (only the loadbang instant is printed; its runtime timestamp is not modelled)'

p61b_adc_var_binop-libpd p61b_adc_var_binop-pdlang:
	compiles $@ $^

# signal sub-patches
r62_01_passthru_zero-hvcc:
	refused $@ $^ '`outlet~` (object 1, in a sub-patch): this sub-patch holds no signal object (e.g. an `inlet~` wired straight to an `outlet~`): hvcc leaves such a sub-graph out of the signal order and its outlet~ delivers hvcc'"'"'s zero buffer; pdlang does not lower that silence'

r62_01_passthru_zero-libpd r62_01_passthru_zero-pdlang:
	compiles $@ $^

r62_02_empty_outlet-hvcc:
	refused $@ $^ '`outlet~` (object 2, in a sub-patch): this sub-patch `outlet~` has no signal connection inside its sub-patch: hvcc'"'"'s parent reads its zero buffer there; pdlang does not lower that silence'

r62_02_empty_outlet-libpd r62_02_empty_outlet-pdlang:
	compiles $@ $^

r62_03_msg_into_inlet-hvcc:
	refused $@ $^ '`inlet~` (object 0, in a sub-patch): a message through a signal sub-patch'"'"'s `inlet~` / `outlet~` is not lowered (only its signal connections are)'

r62_03_msg_into_inlet-libpd r62_03_msg_into_inlet-pdlang:
	compiles $@ $^

e71a_lone_symbol_into_delay-hvcc:
	refused $@ $^ '`msg` (object 2): symbol atom `symbol`: symbols other than `stop` are not supported by the static schedule'

e71a_lone_symbol_into_delay-libpd e71a_lone_symbol_into_delay-pdlang:
	compiles $@ $^

# the run-time control queue
e72b_trigger_s_into_float-hvcc:
	refused $@ $^ '`t` (object 2): trigger cast `s` is not supported (only a, b, f)'

e72b_trigger_s_into_float-libpd e72b_trigger_s_into_float-pdlang:
	compiles $@ $^

e72c_pack_symbol_left_into_float-hvcc:
	refused $@ $^ '`f` (object 3): a symbol into `f` / `float` (hvcc stores the symbol'"'"'s hash and outputs that number) is not supported'

e72c_pack_symbol_left_into_float-libpd e72c_pack_symbol_left_into_float-pdlang:
	compiles $@ $^

e73b_queue_set_other_table-hvcc:
	refused $@ $^ '`tabread` (object 4): a `set` naming another table into `tabread` on the run-time control queue (it re-targets the table at run time) is not lowered (the queue lowers `tabread` of its own read-only table only)'

e73b_queue_set_other_table-libpd e73b_queue_set_other_table-pdlang:
	compiles $@ $^

# dac~ arguments and sig~ / osc~ messages
d84e_sameleaf-hvcc:
	refused $@ $^ '`dac~` (object 0): 3 signal connections add into output channel 1 and pdlang cannot prove hvcc'"'"'s order of the adds (the sum is not associative): `sub-canvas 1` and `sub-canvas 2` (two `dac~`s adding into one output buffer) are first reached from the same leaf: their order depends on hvcc'"'"'s connection order there, which is not modelled (hvcc accepts it)'

d84e_sameleaf-libpd d84e_sameleaf-pdlang:
	compiles $@ $^

d84e_noarg_inlet2-hvcc:
	refused $@ $^ 'dac~ (object 0) has 2 inlet(s) but object 1 connects to inlet 2'

d84e_noarg_inlet2-libpd d84e_noarg_inlet2-pdlang:
	refused $@ $^ 'dac~ (object 0) has no connected inlet'

d84e_all_unconnected-hvcc:
	refused $@ $^ 'no `dac~` of the patch (nodes 0, 1) has a connected inlet'

d84e_all_unconnected-libpd d84e_all_unconnected-pdlang:
	refused $@ $^ 'no `dac~` of the patch (nodes 0, 1) has a connected inlet'

# forms hvcc rejects or pdlang does not verify
f85_lx05-hvcc:
	refused $@ $^ '`list` (object 0): `list APPEND`: hvcc upper-cases the list type and compiles it as `list append`, but Pd'"'"'s list sub-selectors are lower case and vanilla Pd does not accept `list APPEND`, so pdlang does not support it'

f85_lx05-libpd f85_lx05-pdlang:
	refused $@ $^ '`list` (object 0): `list APPEND`: vanilla Pd'"'"'s list functions are lower case and it has none named `APPEND`: it posts "list APPEND: unknown function" and creates no box (src/x_list.c `list_new`), so pdlang refuses it too'

f85_lx06-hvcc:
	refused $@ $^ '`list` (object 0): `list Split`: hvcc upper-cases the list type and compiles it as `list split`, but Pd'"'"'s list sub-selectors are lower case and vanilla Pd does not accept `list Split`, so pdlang does not support it'

f85_lx06-libpd f85_lx06-pdlang:
	refused $@ $^ '`list` (object 0): `list Split`: vanilla Pd'"'"'s list functions are lower case and it has none named `Split`: it posts "list Split: unknown function" and creates no box (src/x_list.c `list_new`), so pdlang refuses it too'

f82_vc21-hvcc:
	refused $@ $^ 'vcf~ (object 0) signal inlet 1 is unconnected: hvcc reduces the abstraction'"'"'s inner graph differently for that shape and it is not verified (connect inlet 1)'

f82_vc21-libpd f82_vc21-pdlang:
	compiles $@ $^

# signal sub-patches
p86_sh07-hvcc:
	refused $@ $^ '`inlet~` (object 1, in a sub-patch): a message through a signal sub-patch'"'"'s `inlet~` / `outlet~` is not lowered (only its signal connections are)'

p86_sh07-libpd p86_sh07-pdlang:
	compiles $@ $^

# MIDI
m88_ref_env-hvcc:
	refused $@ $^ 'a signal -> control edge: `env~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

m88_ref_env-libpd m88_ref_env-pdlang:
	refused $@ $^ 'a signal -> control edge: `env~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

m88_ref_bpq-hvcc:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `notein` (object 0) outlet 0 -> `bp~` (object 2) inlet 2'

m88_ref_bpq-libpd m88_ref_bpq-pdlang:
	compiles $@ $^

# forms hvcc rejects or pdlang does not verify
f87_mo06-hvcc:
	refused $@ $^ '`midiout` (object 0): a message into an extern MIDI output send that takes any message (`midiout`'"'"'s `s __hv_midiout @hv_param` / `s __hv_midioutport @hv_param`) that is not a bang or a list of floats is not lowered (`pdlang_host_send` gives the host floats only; hvcc'"'"'s hook reads element 0 as a float whatever its type, and a symbol'"'"'s bits are a pointer, so hvcc'"'"'s own output is build dependent)'

f87_mo06-libpd f87_mo06-pdlang:
	compiles $@ $^

f87_mo11-hvcc:
	refused $@ $^ '`midiout` (object 0): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: creation arg 1 of `midiout` is not a finite number (pd2hv substitutes it as text into `\$$k`; only numbers are verified)'

f87_mo11-libpd f87_mo11-pdlang:
	refused $@ $^ '`midiout` (object 0): `midiout` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

f87_mo16-hvcc:
	refused $@ $^ '`midiout` (object 0): a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue'

f87_mo16-libpd f87_mo16-pdlang:
	compiles $@ $^

f87_no35-hvcc:
	refused $@ $^ '`s` (object 0): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (hvcc'"'"'s send hook reads the floats at fixed places: a shorter message stops hvcc'"'"'s run; a symbol or a mixed message cannot be passed, `pdlang_host_send` gives the host floats only)'

f87_no35-libpd f87_no35-pdlang:
	refused $@ $^ '`s` (object 0): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (pdlang'"'"'s host output, `pdlang_host_send`, passes the host the MIDI message'"'"'s floats only; in Pd the box is a plain `send` to that name)'

f87_pg35-hvcc:
	refused $@ $^ '`s` (object 0): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (hvcc'"'"'s send hook reads the floats at fixed places: a shorter message stops hvcc'"'"'s run; a symbol or a mixed message cannot be passed, `pdlang_host_send` gives the host floats only)'

f87_pg35-libpd f87_pg35-pdlang:
	refused $@ $^ '`s` (object 0): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (pdlang'"'"'s host output, `pdlang_host_send`, passes the host the MIDI message'"'"'s floats only; in Pd the box is a plain `send` to that name)'

f88_ba29-hvcc:
	refused $@ $^ '`bitand~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitand~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_ba29-libpd f88_ba29-pdlang:
	refused $@ $^ '`bitand~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitand~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bo29-hvcc:
	refused $@ $^ '`bitor~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bo29-libpd f88_bo29-pdlang:
	refused $@ $^ '`bitor~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bx29-hvcc:
	refused $@ $^ '`bitxor~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitxor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bx29-libpd f88_bx29-pdlang:
	refused $@ $^ '`bitxor~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitxor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bn23-hvcc:
	refused $@ $^ '`bitnot~` (object 0) has no inlet 1: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 inlet (0) and hv2ir rejects a connection into an out-of-range let'

f88_bn23-libpd f88_bn23-pdlang:
	refused $@ $^ '`bitnot~` (object 0) has no inlet 1: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 inlet (0) and hv2ir rejects a connection into an out-of-range let'

# signal binops
f92_bw01-hvcc:
	refused $@ $^ '`bitand~` (object 0) has no inlet 2: object 5 is connected to it, but hvcc'"'"'s libs/cyclone/bitand~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw01-libpd f92_bw01-pdlang:
	refused $@ $^ '`bitand~` (object 0) has no inlet 2: object 5 is connected to it, but hvcc'"'"'s libs/cyclone/bitand~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw02-hvcc:
	refused $@ $^ '`bitand~` (object 0) has no outlet 1: it is connected to object 3, but hvcc'"'"'s libs/cyclone/bitand~.pd has 1 outlet (0) and hv2ir rejects a connection from an out-of-range let'

f92_bw02-libpd f92_bw02-pdlang:
	refused $@ $^ '`bitand~` (object 0) has no outlet 1: it is connected to object 3, but hvcc'"'"'s libs/cyclone/bitand~.pd has 1 outlet (0) and hv2ir rejects a connection from an out-of-range let'

f92_bw03-hvcc:
	refused $@ $^ '`bitor~` (object 0) has no inlet 2: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw03-libpd f92_bw03-pdlang:
	refused $@ $^ '`bitor~` (object 0) has no inlet 2: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw04-hvcc:
	refused $@ $^ '`cyclone/bitxor~` (object 0) has no inlet 2: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitxor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw04-libpd f92_bw04-pdlang:
	refused $@ $^ '`cyclone/bitxor~` (object 0) has no inlet 2: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitxor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw05-hvcc:
	refused $@ $^ '`bitnot~` (object 0) has no inlet 1: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 inlet (0) and hv2ir rejects a connection into an out-of-range let'

f92_bw05-libpd f92_bw05-pdlang:
	refused $@ $^ '`bitnot~` (object 0) has no inlet 1: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 inlet (0) and hv2ir rejects a connection into an out-of-range let'

f92_bw06-hvcc:
	refused $@ $^ '`bitnot~` (object 0) has no outlet 1: it is connected to object 2, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 outlet (0) and hv2ir rejects a connection from an out-of-range let'

f92_bw06-libpd f92_bw06-pdlang:
	refused $@ $^ '`bitnot~` (object 0) has no outlet 1: it is connected to object 2, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 outlet (0) and hv2ir rejects a connection from an out-of-range let'

f92_bs04-hvcc:
	refused $@ $^ '+~ (object 0) has a scalar arg 0 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

f92_bs04-libpd f92_bs04-pdlang:
	compiles $@ $^

f92_bs05-hvcc:
	refused $@ $^ '*~ (object 0) has a scalar arg 0 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

f92_bs05-libpd f92_bs05-pdlang:
	compiles $@ $^

f92_bz01-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (+~) is not modelled'

f92_bz01-libpd f92_bz01-pdlang:
	compiles $@ $^

f92_bz02-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (+~) is not modelled'

f92_bz02-libpd f92_bz02-pdlang:
	compiles $@ $^

f92_bz03-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (*~) is not modelled'

f92_bz03-libpd f92_bz03-pdlang:
	compiles $@ $^

f92_bz10-hvcc:
	refused $@ $^ '*~ (object 2) has no scalar arg and no signal on inlet 1: `*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 1 (*~) is not modelled'

f92_bz10-libpd f92_bz10-pdlang:
	compiles $@ $^

# delay lines
ds14_cascade_s_chain_delay-hvcc:
	refused $@ $^ 's~ (object 5): its input chain holds the delay-line object object 2 in a patch with cascaded delay lines: the order of that read against the signal send'"'"'s var read is not modelled'

ds14_cascade_s_chain_delay-libpd ds14_cascade_s_chain_delay-pdlang:
	refused $@ $^ 's~ (object 5): its input chain holds the delay-line object object 2 in a patch with cascaded delay lines: the order of that read against the signal send'"'"'s var read is not modelled'

# host parameters. hvcc compiles e97n; its host-parameter descriptor (one `@hv_param`) equals that of
# hvfpar-hp97d_lop_in0_host (X 0 1 0.5), which `param-info` checks against hvcc's (cases/hvfpar.mk).
e97n_hip_in0_host-hvcc:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `r` (object 0) outlet 0 -> `hip~` (object 1) inlet 0'

e97n_hip_in0_host-libpd e97n_hip_in0_host-pdlang:
	compiles $@ $^

# signal binops
e98a_reroute_fanin_ident_first-hvcc:
	refused $@ $^ '*~ (object 2) reaches a fan-in at dac~ (object 5) through the identity object 1 reduced before it: hvcc appends the re-routed connection at that moment, and the order of that sum is not verified'

e98a_reroute_fanin_ident_first-libpd e98a_reroute_fanin_ident_first-pdlang:
	compiles $@ $^

e98b_mul_into_dead_lop-hvcc:
	refused $@ $^ '*~ (object 1) feeds lop~ (object 2) which has no outgoing edge: whether hvcc keeps that dead object before fma_replacement is not verified (only a `snapshot~` and a binop are)'

e98b_mul_into_dead_lop-libpd e98b_mul_into_dead_lop-pdlang:
	compiles $@ $^

pw27_deleted_mul_left-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (pow~) is not modelled'

pw27_deleted_mul_left-libpd pw27_deleted_mul_left-pdlang:
	compiles $@ $^

pw30_arg_plus_sig-hvcc:
	refused $@ $^ 'pow~ (object 2) has a scalar arg 2 AND a connection into inlet 1 (from object 1): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

pw30_arg_plus_sig-libpd pw30_arg_plus_sig-pdlang:
	compiles $@ $^

pw31_mixed_right-hvcc:
	refused $@ $^ '`pow~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

pw31_mixed_right-libpd pw31_mixed_right-pdlang:
	refused $@ $^ '`pow~` (object 2): a signal binop inlet has both a signal and a control connection: vanilla Pd keeps the control value as the inlet'"'"'s scalar, which it reads only while no signal is connected, so the value has no effect here; pdlang does not build such an inlet in libpd / pdlang mode'

pw32_mixed_left-hvcc:
	refused $@ $^ '`pow~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

pw32_mixed_left-libpd pw32_mixed_left-pdlang:
	refused $@ $^ '`pow~` (object 2): a signal binop inlet has both a signal and a control connection: vanilla Pd keeps the control value as the inlet'"'"'s scalar, which it reads only while no signal is connected, so the value has no effect here; pdlang does not build such an inlet in libpd / pdlang mode'

pw33_inlet2-hvcc:
	refused $@ $^ '`pow~` (object 2) has no inlet 2: object 1 is connected to it, but a heavy `pow` has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

pw33_inlet2-libpd pw33_inlet2-pdlang:
	compiles $@ $^

f99b_a01-hvcc:
	refused $@ $^ '`*~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

f99b_a01-libpd f99b_a01-pdlang:
	refused $@ $^ '`*~` (object 2): a signal binop inlet has both a signal and a control connection: vanilla Pd keeps the control value as the inlet'"'"'s scalar, which it reads only while no signal is connected, so the value has no effect here; pdlang does not build such an inlet in libpd / pdlang mode'

f99b_a02-hvcc:
	refused $@ $^ '`*~` (object 3): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

f99b_a02-libpd f99b_a02-pdlang:
	refused $@ $^ '`*~` (object 3): a signal binop inlet has both a signal and a control connection: vanilla Pd keeps the control value as the inlet'"'"'s scalar, which it reads only while no signal is connected, so the value has no effect here; pdlang does not build such an inlet in libpd / pdlang mode'

f99b_c03-hvcc:
	refused $@ $^ '`pd @hv_obj __neg~f`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

f99b_c03-libpd f99b_c03-pdlang:
	refused $@ $^ '`pd @hv_obj __neg~f`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as one'

# hvcc IR boxes
phvir_sig-hvcc:
	refused $@ $^ '`pd @hv_obj __rpole~f`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_sig-libpd phvir_sig-pdlang:
	refused $@ $^ '`pd @hv_obj __rpole~f`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as one'

phvir_ctl-hvcc:
	refused $@ $^ '`pd @hv_obj var`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_ctl-libpd phvir_ctl-pdlang:
	refused $@ $^ '`pd @hv_obj var`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as one'

phvir_args-hvcc:
	refused $@ $^ '`pd @hv_obj table phvir_buf 1024`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_args-libpd phvir_args-pdlang:
	refused $@ $^ '`pd @hv_obj table phvir_buf 1024`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as one'

phvir_nested-hvcc:
	refused $@ $^ '`pd @hv_obj __gt~f 0.5`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_nested-libpd phvir_nested-pdlang:
	refused $@ $^ '`pd @hv_obj __gt~f 0.5`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as one'

phvir_two-hvcc:
	refused $@ $^ '`pd @hv_obj __delay`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_two-libpd phvir_two-pdlang:
	refused $@ $^ '`pd @hv_obj random`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as one'

phvir_abs-hvcc:
	refused $@ $^ '`pd @hv_obj __samphold~f`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_abs-libpd phvir_abs-pdlang:
	refused $@ $^ '`pd @hv_obj __samphold~f`: a `pd @hv_obj` box whose canvas holds no box (comments at most) is not lowered by pdlang (but `pd @hv_obj log2` / `log10`): to Pd it is an empty sub-patch named `@hv_obj` (src/g_canvas.c `canvas_restore`) that does nothing, not the hvcc IR object it names, and pdlang refuses it rather than compile it as one'

# the run-time control queue
h100_hsl_shared_recv-hvcc:
	refused $@ $^ '*~ (object 3) has no scalar arg and no signal on inlet 1: sig~ (a box the compiler adds) inlet 0 is connected (from object 0); sig~ has only a control inlet (runtime value), out of the signal-graph scope'

h100_hsl_shared_recv-libpd h100_hsl_shared_recv-pdlang:
	compiles $@ $^

h100_del_extra_args-hvcc:
	refused $@ $^ '`del` (object 1): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `del` takes at most 1 creation arg(s) in hvcc'"'"'s libs/pd/del.pd'

h100_del_extra_args-libpd h100_del_extra_args-pdlang:
	compiles $@ $^

# signal sub-patches
s101_c2-hvcc:
	refused $@ $^ '*~ (object 7) has no scalar arg and no signal on inlet 1: sig~ (a box the compiler adds) inlet 0 is connected (from object 6); sig~ has only a control inlet (runtime value), out of the signal-graph scope'

s101_c2-libpd s101_c2-pdlang:
	compiles $@ $^

# control tables
t101_set-hvcc:
	refused $@ $^ '`tabwrite~` (object 3): a `set` message into `tabwrite~` (hvcc re-targets `__tabwrite_stoppable~f` and re-reads the table'"'"'s size at run time) is not supported in hvcc mode'

t101_set-libpd t101_set-pdlang:
	refused $@ $^ '`tabwrite~` (object 3): a `set` message into `tabwrite~` (Pd'"'"'s tabwrite_tilde_set, a table named at run time) is not supported in libpd / pdlang mode'
