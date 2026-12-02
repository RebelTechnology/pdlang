# hvcc mode's refusals: each patch is a shape hvcc mode refuses, with a diagnostic naming the box and the cause
# (hvcc rejects it too, or its hvcc behaviour is not verified). Every row compiles the patch natively in hvcc mode
# and passes when the compile is refused with today's diagnostic text (no golden: nothing renders). A reworded
# diagnostic fails its row: update the text here, never the patch. Two patches refuse only when their plain
# receives are exposed to the host, as every hvcc parity build exposes them (their RECEIVE_ALL arguments).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
RECEIVE_ALL.e93_hostr_osc_phase := 1
RECEIVE_ALL.h100_del_extra_args := 1

# delay lines
e_dollar-hvcc:
	refused $@ $^ 'delwrite~ (object 1) table name `$$1` contains `$$`: dollar-argument names are not supported'

e_dupw-hvcc:
	refused $@ $^ 'delwrite~ (object 2) table `a` is already written by delwrite~ (object 1): two delwrite~ with one name are not supported'

e_long-hvcc:
	refused $@ $^ 'delread~ (object 2) delay 15 ms is longer than its delwrite~ `a` (10 ms): not supported (hvcc'"'"'s head wraps the u32 and asserts)'

e_nowriter-hvcc:
	refused $@ $^ 'delread~ (object 1) reads table `zz` but no delwrite~ writes it'

h2_nowriter-hvcc:
	refused $@ $^ 'vd~ (object 1) reads table `nobody` but no delwrite~ writes it (and there is no `table del-nobody <size>`)'

h4_dollar-hvcc:
	refused $@ $^ 'delwrite~ (object 1) table name `\$$1-a` contains `$$`: dollar-argument names are not supported'

h5_vdtime_from_delay-hvcc:
	refused $@ $^ 'vd~ (object 4) delay time depends on the delay-line read (object 2): that schedule is not verified'

# signal fan-in
k4_refused_mulzero_fanin-hvcc:
	refused $@ $^ 'node 4 inlet 1 has 2 signal connections and one comes from `*~ 0` (node 3), which hvcc deletes with its connections: that fan-in is not verified'

# the static control schedule
h05_env-hvcc:
	refused $@ $^ '`env~` (object 10): control that reads a signal is outside the static loadbang schedule'

h10_self_retrigger-hvcc:
	refused $@ $^ '`del` (object 3): a del reached from more than one scheduled instant (a self-retriggering del / metro-like loop, or a del re-armed by a later del) is outside the static schedule'

h11_msg_into_dac-hvcc:
	refused $@ $^ 'message edge from `msg` (node 9) into the signal-only object `dac~` (node 2) inlet 0: a message edge into a signal-only object is not supported'

h12_signal_into_msg-hvcc:
	refused $@ $^ 'signal outlet 0 of [line~] (object 1) is connected to a control inlet of [message box] (object 9)'

h13_dollar0-hvcc:
	refused $@ $^ '`msg` (node 9): message atom `\$$0` ($$0 / non-numeric $$) is not supported'

h17_del_units-hvcc:
	refused $@ $^ '`del` (object 3): del with more than one arg (time units) is not supported'

h18_trigger_s-hvcc:
	refused $@ $^ '`t` (object 5): trigger cast `s` is not supported (only a, b, f)'

# dac~ arguments and sig~ / osc~ messages
e01_dac_ch3-hvcc:
	refused $@ $^ 'dac~ (object 1) channel 3 is outside 1..2: pdlang renders stereo only'

e02_dac_ch0-hvcc:
	refused $@ $^ 'dac~ (object 1) channel 0 is outside 1..2: pdlang renders stereo only'

e03_dac_nonint-hvcc:
	refused $@ $^ 'dac~ (object 1) channel argument `2.0` is not an integer (hvcc parses it with int())'

e04_dac_symbol-hvcc:
	refused $@ $^ 'dac~ (object 1) channel argument `left` is not an integer (hvcc parses it with int())'

e05_dac_dup-hvcc:
	refused $@ $^ 'dac~ (object 2) inlets 0 and 1 both write channel 1: two dac~ inlets on one channel are not verified against hvcc'

e06_dac_inlet_beyond-hvcc:
	refused $@ $^ 'dac~ (object 2) has 1 inlet(s) but object 1 connects to inlet 1'

e01_sig_plus_msg_freq-hvcc:
	refused $@ $^ 'osc~ (object 3) has a signal on its frequency inlet 0 and also a message edge into inlet 0 (from object 1): hvcc'"'"'s signal-rate __phasor~f ignores frequency messages, a mixed signal + message frequency inlet is not supported'

e02_sig_into_phase-hvcc:
	refused $@ $^ 'osc~ (object 2) inlet 1 is connected (from object 0): only a constant osc~ <f> or loadbang-schedule messages into its frequency / phase inlets are supported (a signal-rate osc~ input is not)'

e09_sig_inlet1-hvcc:
	refused $@ $^ 'message edge from `msg` (node 1) into `sig~` (node 2) inlet 1: sig~ has 1 inlet(s) in hvcc'

e10_osc_inlet2-hvcc:
	refused $@ $^ 'message edge from `msg` (node 1) into `osc~` (node 2) inlet 2: osc~ has 2 inlet(s) in hvcc'

e11_sig_symarg-hvcc:
	refused $@ $^ '`sig~` (object 2): a message-driven sig~ needs no creation arg or one number'

e12_osc_phase_one-hvcc:
	refused $@ $^ '`osc~` (object 2): osc~ phase 2 wraps to a value whose (uint32)(p * 2^32) is undefined in C (non-finite or exactly 1.0)'

re1_dac_11-hvcc:
	refused $@ $^ 'dac~ (object 2) inlets 0 and 1 both write channel 1: two dac~ inlets on one channel are not verified against hvcc'

re2_dac_ch3-hvcc:
	refused $@ $^ 'dac~ (object 1) channel 3 is outside 1..2: pdlang renders stereo only'

re3_msg_into_abs-hvcc:
	refused $@ $^ 'message edge from `msg` (node 1) into the signal-only object `abs~` (node 2) inlet 0: a message edge into a signal-only object is not supported'

# throw~ / catch~, samphold~ and the mtof~ family
e01_catch_inlet-hvcc:
	refused $@ $^ 'catch~ (object 2) has an incoming edge (from object 4): hvcc'"'"'s catch~ receive has no inlet (hv2ir: connects to out-of-range let)'

e02_catch_nothrow-hvcc:
	refused $@ $^ 'catch~ (object 2) `b` has no connected throw~ with that name: hvcc drops it and its connections (not reproduced in pdlang)'

e01_ftom_arg-hvcc:
	refused $@ $^ 'ftom~ (object 2) has 1 creation argument(s): hvcc'"'"'s libs/pd/ftom~.pd reads no `$$N`; pdlang lowers only the bare `ftom~` (argument handling not verified)'

e02_powtodb_inlet1-hvcc:
	refused $@ $^ 'powtodb~ (object 3) inlet 1 is connected (from object 2): hvcc'"'"'s libs/pd/powtodb~.pd has one `inlet~` (the `__log2~f` chain'"'"'s input) and no inlet 1'

e03_rmstodb_noinput-hvcc:
	refused $@ $^ 'rmstodb~ (object 0) has no signal into inlet 0: hvcc'"'"'s zero-buffer input to its `__log2~f` chain (logf(+0) = -inf) is not verified in pdlang'

e08_mtof_arg-hvcc:
	refused $@ $^ 'mtof~ (object 1) has creation arguments: hvcc'"'"'s mtof~.pd declares none and ignoring them is not verified in pdlang'

e11_dbtorms_inlet1-hvcc:
	refused $@ $^ 'dbtorms~ (object 2) inlet 1 is connected (from object 1); hvcc'"'"'s dbtorms~ has a single signal inlet (0)'

e12_samphold_inlet2-hvcc:
	refused $@ $^ 'samphold~ (object 2) inlet 2 is connected (from object 1); hvcc'"'"'s samphold~ has two signal inlets (0 = x, 1 = control)'

# control binops and non-finite arguments
e04_div_int_ub-hvcc:
	refused $@ $^ '`div` (object 2): `(int) 3000000000` (the div left operand) is undefined in C'

e05_binop_nan-hvcc:
	refused $@ $^ '`*` (object 2): the control binop result Mul(inf, 0) is NaN: its sign / payload is target-defined'

e06_b34_sig_inf-hvcc:
	refused $@ $^ '`sig~` (object 0) creation argument 1 is the text `inf`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e07_b34_osc_nan-hvcc:
	refused $@ $^ '`osc~` (object 0) creation argument 1 is the text `nan`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e08_b34_mul_neginf-hvcc:
	refused $@ $^ '`*~` (object 1) creation argument 1 is the text `-inf`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e09_b34_lop_inf-hvcc:
	refused $@ $^ '`lop~` (object 1) creation argument 1 is the text `inf`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e10_b34_ctl_plus_NaN-hvcc:
	refused $@ $^ '`+` (object 2) creation argument 1 is the text `NaN`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

e11_b34_clip_Infinity-hvcc:
	refused $@ $^ '`clip~` (object 1) creation argument 1 is the text `-Infinity`: hvcc cannot convert inf / nan text into a float (refused at generation), so pdlang refuses it'

j5x_selfcold_hvcc_crash-hvcc:
	refused $@ $^ '`+` (object 9): is connected to its own inlet (outlet 0 -> inlet 1): hvcc fails at generation on a control self-connection, so it is not supported'

# message boxes and sends
e02_remote_from_outlet1-hvcc:
	refused $@ $^ '`msg` (node 2): a message box with `;` remote messages fed from outlet 1 of node 1: hvcc re-wires its remote parts from OUTLET 0 of that object (pd2hv __create_send_recv); not supported'

e04_send_right_inlet-hvcc:
	refused $@ $^ '`s` (object 2): a connection into the right inlet of a control send is not supported (hvcc: a name should be given)'

e05_remote_in_subpatch-hvcc:
	refused $@ $^ '`msg` (node 1048577): a message box with `;` remote messages inside a sub-patch is not supported (hvcc wires its remote parts from the sub-patch'"'"'s own upstream objects)'

e06_recv_priority_arg-hvcc:
	refused $@ $^ '`r` (object 2): a control send / receive with more than one argument (`@hv_param`, `@hv_event`, a receiver priority) is not supported'

e08_edge_into_receive-hvcc:
	refused $@ $^ '`r` (object 3): a connection into a control receive (setting its name) is not supported'

# control maths
e02_unop_creation_arg-hvcc:
	refused $@ $^ '`sqrt` (object 2): a control unop takes no creation arg in hvcc (its libs/pd abstraction has no `$$1`), so one is not supported'

e04_mod_int_k_zero-hvcc:
	refused $@ $^ '`mod` (object 2): `mod 0.5`: `(int) 0.5` is 0, so `(int) f % (int) k` divides by zero in C (hvcc only tests `k == 0.0f`)'

e05_shl_count_32-hvcc:
	refused $@ $^ '`<<` (object 2): the shift count `(int) 32` = 32 is outside 0..31: undefined in C (x86 / wasm mask it, ARM does not)'

e06_max_signed_zero-hvcc:
	refused $@ $^ '`max` (object 2): `fmaxf(-0, 0)` of a +0 / -0 pair is libm-defined (glibc and musl differ)'

e07_bimod_int_overflow-hvcc:
	refused $@ $^ '`%` (object 2): `-2147483648 % -1` overflows int in C'

e08_unop_nan-hvcc:
	refused $@ $^ '`sin` (object 2): the control unop result Sin(inf) is NaN: its sign / payload is target-defined'

e10_unop_inlet1-hvcc:
	refused $@ $^ '`abs` (object 2): a control unop has one inlet in hvcc (no inlet 1)'

e11_shr_negative_count-hvcc:
	refused $@ $^ '`>>` (object 2): the shift count `(int) -1` = -1 is outside 0..31: undefined in C (x86 / wasm mask it, ARM does not)'

e13_mod_left_int_ub-hvcc:
	refused $@ $^ '`mod` (object 2): `(int) 3000000000` (the mod left operand) is undefined in C'

# control values
e02_symbol_into_f-hvcc:
	refused $@ $^ '`@hv __var` (node 4): a symbol into `f` / `float` (hvcc stores the symbol'"'"'s hash and outputs that number) is not supported (inside `f`, node 2)'

e03_symbol_into_pack-hvcc:
	refused $@ $^ '`@hv __pack` (node 4): a symbol into `pack` (hvcc stores a hash, or reads element 1 of the message) is not supported (inside `pack`, node 2)'

e04_sel_no_args-hvcc:
	refused $@ $^ '`sel` (object 2): `sel` needs at least one argument (hvcc: "At least one argument is required.")'

e05_sel_duplicate_hash-hvcc:
	refused $@ $^ '`sel` (object 2): `sel` has two cases with the same hash (hvcc: "All arguments ... must be unique", or a duplicate C `case` label)'

e06_route_underscore_case-hvcc:
	refused $@ $^ '`route` (object 2): `route` case `1_0`: Python'"'"'s float() reads it as a number but pdlang does not (digit underscores), so its hash is not verified'

e07_lone_symbol_into_route-hvcc:
	refused $@ $^ '`@hv __switchcase route` (node 4): a lone `symbol` atom into `sel` / `route` / `swap`: hvcc reads element 1 of a 1-element message (past its end: undefined) (inside `route`, node 2)'

e08_unpack_no_args-hvcc:
	refused $@ $^ '`unpack` (object 2): `unpack` needs at least one argument (hvcc: "Unpack requires at least one argument.")'

e09_pack_bad_arg-hvcc:
	refused $@ $^ '`pack` (object 2): `pack` argument 1 is not supported (hvcc: ERROR_PACK_FLOAT_ARGUMENTS)'

e10_abs_symbol_arg-hvcc:
	refused $@ $^ '`int` (object 2): `int` creation arg 1 is not a finite number (hvcc'"'"'s `@hv_arg` is a float)'

e11_abs_extra_arg-hvcc:
	refused $@ $^ '`mtof` (object 2): `mtof` takes at most 0 creation arg(s) in hvcc'"'"'s libs/pd abstraction (extra args are not verified)'

e12_sel_nonfinite_case-hvcc:
	refused $@ $^ '`sel` (object 2): a non-finite `sel` case `inf` (inf / nan text, or beyond binary32) is not supported (not verified against hvcc)'

e13_pack_no_inlet-hvcc:
	refused $@ $^ '`pack` (object 2): has no inlet 2 in hvcc'

# lists
e02_list_unknown_type-hvcc:
	refused $@ $^ '`list` (object 2): `list fromsymbol`: hvcc'"'"'s `__list` has no type `fromsymbol` (its types: append prepend split store trim length), so it is not supported'

e03_list_numeric_first_arg-hvcc:
	refused $@ $^ '`list` (object 2): `list 3`: hvcc'"'"'s `__list` has no type `3` (its types: append prepend split store trim length), so it is not supported'

e04_list_split_creation_arg-hvcc:
	refused $@ $^ '`list` (object 2): `list split` with creation args after the sub-selector: hvcc'"'"'s libs/pd/list.pd passes only `$$1` to `__list` and drops the rest (Pd would use them), so it is not supported'

e06_store_insert_uaf-hvcc:
	refused $@ $^ '`@hv __list` (node 26): `list store`: `insert` rebuilds the stored list while it keeps a symbol copied in by the right inlet: hvcc frees the old buffer that symbol'"'"'s string lives in (use-after-free; measured: emcc hvcc prints garbage), so it is not supported (inside `list`, node 23)'

e07_list_reentrant-hvcc:
	refused $@ $^ '`@hv __list` (node 5): `list append` receives a message while its own output is still being propagated (a feedback path): hvcc'"'"'s outgoing message may point into the stored list it is about to replace (use-after-free), so it is not supported (inside `list`, node 2) (inside `list`, node 2)'

e08_split_point_symbol-hvcc:
	refused $@ $^ '`@hv __list` (node 6): `list split`: the split point: hvcc reads a symbol element of the message as a float (its pointer bits, target-dependent), so it is not supported (inside `list`, node 4)'

e09_store_get_no_index-hvcc:
	refused $@ $^ '`@hv __list` (node 7): `list store`: the `get` index: hvcc reads element 1 of a 1-element message, past its end (undefined), so it is not supported (inside `list`, node 4)'

e10_store_set_negative_index-hvcc:
	refused $@ $^ '`@hv __list` (node 7): `list store`: `set` at index -1: hvcc writes before the start of the stored list (undefined), so it is not supported (inside `list`, node 5)'

e11_pack_symbol_from_list-hvcc:
	refused $@ $^ '`@hv __pack` (node 8): a symbol into a `pack` `s` slot that may come from a list object'"'"'s buffer (hvcc stores only the pointer; that buffer can be freed later) is not supported (inside `pack`, node 5)'

e12_store_set_fed_by_list-hvcc:
	refused $@ $^ '`@hv __list` (node 9): `list store`: `set` stores a symbol that may come from another list object'"'"'s buffer (hvcc copies only the pointer; that buffer can be freed later), so it is not supported (inside `list`, node 6)'

e14_split_point_int_overflow-hvcc:
	refused $@ $^ '`@hv __list` (node 7): `list split`: the split point: `(int) 3000000000` is undefined in C, so it is not supported (inside `list`, node 4)'

# timed control
r06_ts_2pow32-hvcc:
	refused $@ $^ '`del` (object 1): a timed message whose timestamp can reach 2^32 samples (hvcc'"'"'s 32-bit sample timestamps wrap) is not supported'

r07_timer_into_binop-hvcc:
	refused $@ $^ '`timer` (object 3): a `timer` output that reaches anything but a `print` inlet directly is not lowered (its value is computed at init from the run-time sample rate)'

r08_timer_arg-hvcc:
	refused $@ $^ '`timer` (object 3): a `timer` creation arg is dropped by hvcc (libs/pd/timer.pd has no `$$1`): not verified, so it is not supported'

r09_pipe_two_args-hvcc:
	refused $@ $^ '`pipe` (object 2): a `pipe` with more than one creation arg (Pd'"'"'s typed pipe; hvcc'"'"'s libs/pd/pipe.pd keeps only `$$1`) is not supported'

r10_del_overflow_inf-hvcc:
	refused $@ $^ '`del` (object 1): a non-finite delay time on the timed path (hvcc'"'"'s conversion of it to a sample count is undefined) is not supported'

# the run-time control queue
q46_r01_metro_period_2pow32-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `metro` (object 1): a delay period whose sample count is not representable as hvcc'"'"'s 32-bit unsigned sample count for some sample rate <= 192 kHz (hvcc'"'"'s conversion is undefined there)'

q46_r04_remote_send_from_metro-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `msg` (object 2): a `;` remote send on the run-time control queue path is not lowered'

q46_r07_symbol_into_f-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `@hv __var` (object 18): a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue (inside `f`, object 3)'

q46_r08_metro_unit_args-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `metro` (object 1): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `metro` takes at most 1 creation arg(s) in hvcc'"'"'s libs/pd/metro.pd'

# libs/pd abstractions
m47_r02_random_seed_negative-hvcc:
	refused $@ $^ '`@hv __random` (node 7): a `random` seed whose conversion to hvcc'"'"'s 32-bit unsigned state is undefined in C (NaN, or not in (-1, 2^32)), so it is not supported (inside `random`, node 3)'

m47_r03_random_seed_2pow32-hvcc:
	refused $@ $^ '`@hv __random` (node 7): a `random` seed whose conversion to hvcc'"'"'s 32-bit unsigned state is undefined in C (NaN, or not in (-1, 2^32)), so it is not supported (inside `random`, node 3)'

m47_r05_lib_loadbang_tie-hvcc:
	refused $@ $^ '`makenote` (object 1): its libs/pd abstraction has a loadbang at the same canvas depth as the patch'"'"'s own loadbang: hvcc orders the two by pd2hv'"'"'s receiver instance counter (PdReceiveObject priority `depth * 1000 - instance`), which pdlang does not model, so it is not supported'

m47_r06_top_level_outlet_sig-hvcc:
	refused $@ $^ '`outlet~` (object 2): top-level graphs may not contain inlet~ or outlet~ objects (use adc~ and dac~): hvcc rejects it too (ERROR_NO_TOPLEVEL_SIGNAL_LETS)'

m47_r07_extern_event_capitals-hvcc:
	refused $@ $^ 'conflicting input event names `Go` and `gO` (extern names become capitalised enums; capital letters may not be the only difference): hvcc rejects it too'

m47_r08_trigger_cast_x-hvcc:
	refused $@ $^ '`t` (object 1): trigger cast `x` is not supported (only a, b, f): hvcc rejects it too (ERROR_TRIGGER_ABFS: only a, f, s, b)'

# unknown and unlowered boxes
s48_r02_unknown_after_working_chain-hvcc:
	refused $@ $^ 'unknown object class '"'"'foo~'"'"''

s48_r07_connected_declare_box-hvcc:
	refused $@ $^ '`declare` (object 2): class `declare` is not lowered by pdlang except as an unconnected box (output-neutral in hvcc)'

s48_r08_print_label_quote-hvcc:
	refused $@ $^ '`print` (object 2): print label `a"b` (a `$$`, backslash or quote in the label) is not supported'

# loadbang and __hv_init
p85_hv14-hvcc:
	refused $@ $^ '`s` (object 4): a send to `__hv_init` (an `s` / `send` fed by a message, or a `;` part of a message box) makes every loadbang and every `r __hv_init` of the patch (and of hvcc'"'"'s libs/pd abstractions) fire again: hvcc'"'"'s init receivers all share that name. This is not modelled, so it is not supported'

p85_hv19-hvcc:
	refused $@ $^ '`msg` (node 3): a send to `__hv_init` (an `s` / `send` fed by a message, or a `;` part of a message box) makes every loadbang and every `r __hv_init` of the patch (and of hvcc'"'"'s libs/pd abstractions) fire again: hvcc'"'"'s init receivers all share that name. This is not modelled, so it is not supported'

p85_hv16-hvcc:
	refused $@ $^ '`r` (object 0): an extern `__hv_init` receiver (`@hv_param` / `@hv_event` / `@raw` / `@owl`: the init receiver as a host parameter) is not supported'

p85_hv20-hvcc:
	refused $@ $^ '`tgl` (object 0): a GUI object with the receive name `__hv_init`: pd2hv builds its [receive] at the END of the canvas (its instance number is then not its place in the file), so its place in hvcc'"'"'s init order is not modelled; not supported'

p85_lb26-hvcc:
	refused $@ $^ '`loadbang` (object 2): an explicit `__hv_init` receiver priority (a loadbang / `r __hv_init` creation arg) inside the range hvcc'"'"'s computed priority `depth * 1000 - instance` of another init receiver can take: their order then depends on pd2hv'"'"'s global receive instance counter, which pdlang does not reproduce exactly, so it is not supported'

p85_lb28-hvcc:
	refused $@ $^ '`loadbang` (object 0): an explicit `__hv_init` receiver priority (a loadbang / `r __hv_init` creation arg) inside the range hvcc'"'"'s computed priority `depth * 1000 - instance` of another init receiver can take: their order then depends on pd2hv'"'"'s global receive instance counter, which pdlang does not reproduce exactly, so it is not supported'

# control values
r49_02_symbol_word_arg-hvcc:
	refused $@ $^ '`symbol` (object 1): a `symbol` whose creation arg is a symbol: hvcc'"'"'s `__var` stores it as a hash and outputs that hash, which pdlang does not lower, so it is not supported (a numeric arg is lowered)'

# control tables
r50_01_two_tables_one_name-hvcc:
	refused $@ $^ '`table` (object 3): control table `tt`: a second table of the same name (tables are one public namespace; hv2ir LocalVars.register_object raises "already exists, and the new object is static or unique"); hvcc rejects it too'

r50_02_extern_name_not_word-hvcc:
	refused $@ $^ '`table` (object 2): control table `a-b`: an `@hv_table` name may only hold letters, digits and `_` (HLangTable: "Table names may only contain alphanumeric characters or underscore"); hvcc rejects it too'

r50_03_array_value_inf-hvcc:
	refused $@ $^ 'control table `ai`: the `#A` value `inf` is not finite (hvcc writes `{float(v)}f` into its C, which does not compile)'

r50_04_tabwrite_past_end_after_set-hvcc:
	refused $@ $^ '`@hv __tabwrite` (node 10): control table: a write at index 4 of `w2` (2 floats) after a `set`: hvcc writes past the end of the table'"'"'s buffer (its index was checked against the previous table) (inside `tabwrite`, node 9)'

r50_05_table_size_fraction-hvcc:
	refused $@ $^ '`table` (object 2): control table `tf`: a `table` size that is not a non-negative integer is not supported (hvcc'"'"'s `int()` reading not verified)'

r50_06_table_numeric_name-hvcc:
	refused $@ $^ '`table` (object 2): control table: a numeric `table` name is not supported (hvcc'"'"'s reading not verified)'

r50_08_table_too_long-hvcc:
	refused $@ $^ '`table` (object 2): control table `tl`: 1048577 floats is more than the 1048576 pdlang lowers'

r50_09_tabwrite_index_u32_overflow-hvcc:
	refused $@ $^ '`@hv __tabwrite` (node 6): control table: index 5000000000 is 2^32 or more (hvcc'"'"'s conversion of such an index to an unsigned 32-bit integer is undefined) (inside `tabwrite`, node 5)'

# GUI boxes
r51_01_gui_recv_shared_with_r-hvcc:
	refused $@ $^ '`hsl` (object 3): runtime / host input is outside the static loadbang schedule'

r51_02_gui_send_eq_recv-hvcc:
	refused $@ $^ '`hsl` (object 3): runtime / host input is outside the static loadbang schedule'

r51_03_floatatom_numeric_send-hvcc:
	refused $@ $^ '`floatatom` (node 2): a GUI atom is runtime / host input'

# list store sends and host receives
r52_01_ls_send_float_name-hvcc:
	refused $@ $^ '`@hv __list` (node 8): `list store`: a `list store` `send` whose name element is not a symbol (hvcc hashes a symbol; any other atom gives hash 0) is not supported (inside `list`, node 4)'

r52_02_ls_send_recv_not_print-hvcc:
	refused $@ $^ '`r` (object 6): a receive reached by `list store` `send` (delivered through hvcc'"'"'s input queue at the start of the NEXT process() call, stamped with the current call'"'"'s start) must connect only to `print` inlets: any other object would run at a host-block-dependent time, which pdlang does not model'

r52_03_symbol_hash_append-hvcc:
	refused $@ $^ '`symbol` (object 2): a `symbol` whose creation arg is a symbol: hvcc'"'"'s `__var` stores it as a hash and outputs that hash, which pdlang does not lower, so it is not supported (a numeric arg is lowered)'

r52_04_ls_send_from_metro-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history)'

# signal to control
r53_02_snapshot_into_binop-hvcc:
	refused $@ $^ '`snapshot~` (object 3): a `snapshot~` output that reaches anything but a `print` inlet directly: its value is a run-time signal sample (like `timer`'"'"'s)'

r53_03_threshold_into_float-hvcc:
	refused $@ $^ '`threshold~` (object 1): a `threshold~` output that reaches anything but `print` (directly or through a `bng`): its bangs are run-time signal events'

r53_04_snapshot_arg-hvcc:
	refused $@ $^ '`snapshot~` (object 2): creation args of a signal -> control object that hvcc'"'"'s libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most four numbers)'

r53_05_threshold_deb_overflow-hvcc:
	refused $@ $^ '`threshold~` (object 1): a `threshold~` dead time whose `(int)(ms * sr / 1000)` overflows an int at some sample rate <= 192 kHz (C undefined behaviour in hvcc)'

r53_06_signal_into_threshold_right-hvcc:
	refused $@ $^ '`threshold~` (object 2): a signal into a signal -> control object inlet other than its left (signal) inlet'

r53_07_snapshot_signal_fanin-hvcc:
	refused $@ $^ 'node 4 inlet 0 has 2 signal connections: a signal fan-in into a signal -> control object is not verified (Pd sums the signals into its inlet; pdlang lowers this object from one signal connection only)'

r53_08_inlet_tilde_no_signal_outlet0-hvcc:
	refused $@ $^ '`inlet~` (object 0): a message into a sub-patch `inlet~` that has no signal connection while its left outlet is connected: whether hvcc sends the message there is not modelled'

# MIDI
r54_03_ctlin_symbol_arg-hvcc:
	refused $@ $^ '`ctlin` (object 0): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: creation arg 1 of `ctlin` is not a finite number (pd2hv substitutes it as text into `\$$k`; only numbers are verified)'

r55_03_ctlout_extra_arg-hvcc:
	refused $@ $^ '`ctlout` (object 1): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `ctlout` takes at most 2 creation arg(s) in hvcc'"'"'s libs/pd/ctlout.pd'

r55_04_float_into_extern_noteout-hvcc:
	refused $@ $^ '`s` (object 2): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (hvcc'"'"'s send hook reads the floats at fixed places: a shorter message stops hvcc'"'"'s run; a symbol or a mixed message cannot be passed, `pdlang_host_send` gives the host floats only)'

# cyclone signal objects
r56_02_nested_second_snapshot-hvcc:
	refused $@ $^ '`snapshot~` (object 2): more than one `snapshot~` / more than one `threshold~` in a patch: the order of their outputs within one sample follows hvcc'"'"'s signal-function order, which pdlang does not model'

r56_03_lessthan_arg_and_signal_right-hvcc:
	refused $@ $^ 'lessthan~ (object 3) has a scalar arg 3 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

r57_01_sinx_with_arg-hvcc:
	refused $@ $^ '`cyclone/sinx~` (object 3) has creation args: hvcc'"'"'s libs/cyclone/sinx~.pd body reads none, which pdlang does not model'

r57_02_atan2_right_unconnected-hvcc:
	refused $@ $^ '`cyclone/atan2~` (object 3) has no signal into inlet 1: hvcc feeds its zero buffer to that libs/cyclone/atan2~.pd inlet~, which pdlang does not model'

# host parameters
r58_02_conflicting_attrs-hvcc:
	refused $@ $^ '`r` (object 1): conflicting min/max/default values for parameter `X`: hvcc rejects it too'

r58_03_default_above_max-hvcc:
	refused $@ $^ '`r` (object 0): default parameter value is greater than the maximum (2 > 1; "Receiver will not be exported", an ERROR): hvcc rejects it too'

r58_04_symbol_into_param_send-hvcc:
	refused $@ $^ '`s` (object 2): a message into an extern parameter send (`s <name> @hv_param` / `@hv_event` / `@raw` / `@owl`) that is not 1..=4 floats or a bang is not lowered (`pdlang_host_send` passes floats; hvcc'"'"'s send hook gets any message)'

r58_05_raw_order_dependent-hvcc:
	refused $@ $^ '`r` (object 0): this host parameter declaration is not lowered: `min` set both by `@raw`'"'"'s numbers and by `@raw_min` (hvcc'"'"'s result depends on Python'"'"'s set iteration order)'

r58_06_nonnumeric_min-hvcc:
	refused $@ $^ '`r` (object 0): this host parameter declaration is not lowered: a non-numeric min / max / default `lo` (hvcc warns "must be numbers" and keeps the values read so far; hvcc accepts it)'

r58_07_owl_min_missing_value-hvcc:
	refused $@ $^ '`r` (object 0): `@raw_min` annotation is missing its value (a PdRawException, an ERROR): hvcc rejects it too'

r58_08_bad_name-hvcc:
	refused $@ $^ '`r` (object 0): parameter and event names may only contain alphanumeric characters or underscore: `a-b`: hvcc rejects it too'

r58_09_conflicting_kinds-hvcc:
	refused $@ $^ '`r` (object 0): parameter `X` has conflicting extern types (param != event): hvcc rejects it too'

r59_01_param_to_osc_phase-hvcc:
	refused $@ $^ '`osc~` (object 1): a run-time message into the phase inlet of `osc~` is not lowered (the run-time control queue drives an osc~'"'"'s frequency inlet only; hvcc accepts it)'

r59_04_param_mixed_inlet-hvcc:
	refused $@ $^ '`*~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

# the static control schedule
p61b_adc_var_binop-hvcc:
	refused $@ $^ '`print` (object 6): a `print` reached from a scheduled del bang is not supported (only the loadbang instant is printed; its runtime timestamp is not modelled)'

# signal sub-patches
r62_01_passthru_zero-hvcc:
	refused $@ $^ '`outlet~` (object 1, in a sub-patch): this sub-patch holds no signal object (e.g. an `inlet~` wired straight to an `outlet~`): hvcc leaves such a sub-graph out of the signal order and its outlet~ delivers hvcc'"'"'s zero buffer; pdlang does not lower that silence'

r62_02_empty_outlet-hvcc:
	refused $@ $^ '`outlet~` (object 2, in a sub-patch): this sub-patch `outlet~` has no signal connection inside its sub-patch: hvcc'"'"'s parent reads its zero buffer there; pdlang does not lower that silence'

r62_03_msg_into_inlet-hvcc:
	refused $@ $^ '`inlet~` (object 0, in a sub-patch): a message through a signal sub-patch'"'"'s `inlet~` / `outlet~` is not lowered (only its signal connections are)'

e71a_lone_symbol_into_delay-hvcc:
	refused $@ $^ '`msg` (node 2): symbol atom `symbol`: symbols other than `stop` are not supported by the static schedule'

e71b_sr_root_and_sub-hvcc:
	refused $@ $^ 'r~ (object 2): a signal send / receive at the root of a patch that has one inside a signal sub-patch: their order across graphs is not modelled'

# the run-time control queue
e72a_ctl_float_into_delread-hvcc:
	refused $@ $^ 'message edge from `msg` (node 3) into the signal-only object `delread~` (node 4) inlet 0: a message edge into a signal-only object is not supported'

e72b_trigger_s_into_float-hvcc:
	refused $@ $^ '`t` (object 2): trigger cast `s` is not supported (only a, b, f)'

e72c_pack_symbol_left_into_float-hvcc:
	refused $@ $^ '`@hv __var` (node 6): a symbol into `f` / `float` (hvcc stores the symbol'"'"'s hash and outputs that number) is not supported (inside `f`, node 3)'

e73b_queue_set_other_table-hvcc:
	refused $@ $^ '`metro` (object 1): needs hvcc'"'"'s run-time message queue (a periodic `metro`, a control `line`, or a `del` / `pipe` whose output re-arms its own left inlet): not lowered yet (the static timed table covers only a finite message history); the run-time control queue refuses it: control: `@hv __tabread` (node 22): a `set` naming another table into `tabread` on the run-time control queue (it re-targets the table at run time) is not lowered (the queue lowers `tabread` of its own read-only table only) (inside `tabread`, object 4)'

# dac~ arguments and sig~ / osc~ messages
d84e_sameleaf-hvcc:
	refused $@ $^ '`dac~` (object 0): 3 signal connections add into output channel 1 and pdlang cannot prove hvcc'"'"'s order of the adds (the sum is not associative): `sub-canvas 1` and `sub-canvas 2` (two `dac~`s adding into one output buffer) are first reached from the same leaf: their order depends on hvcc'"'"'s connection order there, which is not modelled (hvcc accepts it)'

d84e_noarg_inlet2-hvcc:
	refused $@ $^ 'dac~ (object 0) has 2 inlet(s) but object 1 connects to inlet 2'

d84e_all_unconnected-hvcc:
	refused $@ $^ 'no `dac~` of the patch (nodes 0, 1) has a connected inlet'

# forms hvcc rejects or pdlang does not verify
f85_lx05-hvcc:
	refused $@ $^ '`list` (object 0): `list APPEND`: hvcc upper-cases the list type and compiles it as `list append`, but Pd'"'"'s list sub-selectors are lower case and vanilla Pd does not accept `list APPEND`, so pdlang does not support it'

f85_lx06-hvcc:
	refused $@ $^ '`list` (object 0): `list Split`: hvcc upper-cases the list type and compiles it as `list split`, but Pd'"'"'s list sub-selectors are lower case and vanilla Pd does not accept `list Split`, so pdlang does not support it'

f82_vc21-hvcc:
	refused $@ $^ 'vcf~ (object 0) signal inlet 1 is unconnected: hvcc reduces the abstraction'"'"'s inner graph differently for that shape and it is not verified (connect inlet 1)'

# signal sub-patches
p86_sh07-hvcc:
	refused $@ $^ '`inlet~` (object 1, in a sub-patch): a message through a signal sub-patch'"'"'s `inlet~` / `outlet~` is not lowered (only its signal connections are)'

# MIDI
m88_ref_env-hvcc:
	refused $@ $^ 'a signal -> control edge: `env~` (object 4) outlet 0 -> `print` (object 5) inlet 0'

m88_ref_bpq-hvcc:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `notein` (object 0) outlet 0 -> `bp~` (object 2) inlet 2'

# forms hvcc rejects or pdlang does not verify
f87_mo06-hvcc:
	refused $@ $^ '`s` (node 3): a message into an extern MIDI output send that takes any message (`midiout`'"'"'s `s __hv_midiout @hv_param` / `s __hv_midioutport @hv_param`) that is not a bang or a list of floats is not lowered (`pdlang_host_send` gives the host floats only; hvcc'"'"'s hook reads element 0 as a float whatever its type, and a symbol'"'"'s bits are a pointer, so hvcc'"'"'s own output is build dependent) (inside `midiout`, node 0)'

f87_mo11-hvcc:
	refused $@ $^ '`midiout` (object 0): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: creation arg 1 of `midiout` is not a finite number (pd2hv substitutes it as text into `\$$k`; only numbers are verified)'

f87_mo16-hvcc:
	refused $@ $^ '`@hv __var` (node 9): a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue (inside `midiout`, node 0)'

f87_no35-hvcc:
	refused $@ $^ '`s` (object 0): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (hvcc'"'"'s send hook reads the floats at fixed places: a shorter message stops hvcc'"'"'s run; a symbol or a mixed message cannot be passed, `pdlang_host_send` gives the host floats only)'

f87_pg35-hvcc:
	refused $@ $^ '`s` (object 0): a message into an extern MIDI output send (`s __hv_<x>out @hv_param`) with fewer floats than its send hook reads, or with an element that is not a float, is not lowered (hvcc'"'"'s send hook reads the floats at fixed places: a shorter message stops hvcc'"'"'s run; a symbol or a mixed message cannot be passed, `pdlang_host_send` gives the host floats only)'

f88_ba29-hvcc:
	refused $@ $^ '`bitand~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitand~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bo29-hvcc:
	refused $@ $^ '`bitor~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bx29-hvcc:
	refused $@ $^ '`bitxor~` (object 0) has no inlet 2: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitxor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f88_bn23-hvcc:
	refused $@ $^ '`bitnot~` (object 0) has no inlet 1: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 inlet (0) and hv2ir rejects a connection into an out-of-range let'

# signal binops
f92_bw01-hvcc:
	refused $@ $^ '`bitand~` (object 0) has no inlet 2: object 5 is connected to it, but hvcc'"'"'s libs/cyclone/bitand~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw02-hvcc:
	refused $@ $^ '`bitand~` (object 0) has no outlet 1: it is connected to object 3, but hvcc'"'"'s libs/cyclone/bitand~.pd has 1 outlet (0) and hv2ir rejects a connection from an out-of-range let'

f92_bw03-hvcc:
	refused $@ $^ '`bitor~` (object 0) has no inlet 2: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw04-hvcc:
	refused $@ $^ '`cyclone/bitxor~` (object 0) has no inlet 2: object 3 is connected to it, but hvcc'"'"'s libs/cyclone/bitxor~.pd has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f92_bw05-hvcc:
	refused $@ $^ '`bitnot~` (object 0) has no inlet 1: object 4 is connected to it, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 inlet (0) and hv2ir rejects a connection into an out-of-range let'

f92_bw06-hvcc:
	refused $@ $^ '`bitnot~` (object 0) has no outlet 1: it is connected to object 2, but hvcc'"'"'s libs/cyclone/bitnot~.pd has 1 outlet (0) and hv2ir rejects a connection from an out-of-range let'

f92_bs04-hvcc:
	refused $@ $^ '+~ (object 0) has a scalar arg 0 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

f92_bs05-hvcc:
	refused $@ $^ '*~ (object 0) has a scalar arg 0 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

f92_bz01-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (+~) is not modelled'

f92_bz02-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (+~) is not modelled'

f92_bz03-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (*~) is not modelled'

f92_bz10-hvcc:
	refused $@ $^ '*~ (object 2) has no scalar arg and no signal on inlet 1: `*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 1 (*~) is not modelled'

# host parameters
e93_hostr_osc_phase-hvcc:
	refused $@ $^ '`osc~` (object 4): a run-time message into the phase inlet of `osc~` is not lowered (the run-time control queue drives an osc~'"'"'s frequency inlet only; hvcc accepts it)'

c95n_runtime_phase-hvcc:
	refused $@ $^ '`phasor~` (object 1): a run-time message into the phase inlet of `phasor~` whose value is only known at run time is not lowered (hvcc wraps it with unbounded `while` loops before (uint32)(p * 2^32); the run-time control queue lowers a constant phase only; hvcc accepts it)'

# delay lines
ds14_cascade_s_chain_delay-hvcc:
	refused $@ $^ 's~ (object 5): its input chain holds the delay-line object object 2 in a patch with cascaded delay lines: the order of that read against the signal send'"'"'s var read is not modelled'

# host parameters. hvcc compiles e97m and e97n; their host-parameter descriptors (one `@hv_param` each) equal those
# of hvfpar-hp97k_lop_vd_host (Time 1 20 10) and hvfpar-hp97d_lop_in0_host (X 0 1 0.5), which `param-info` checks
# against hvcc's (cases/hvfpar.mk).
e97m_delread_time_host-hvcc:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `*` (object 1) outlet 0 -> `delread~` (object 2) inlet 0 (its delay-time inlet re-seeks the read head from the table'"'"'s write head and re-arms two `__delay` timers in hvcc, libs/pd/delread~.pd; pdlang'"'"'s delay lines are a static schedule fixed at init, so a run-time delay time is not lowered)'

e97n_hip_in0_host-hvcc:
	refused $@ $^ 'a control edge into a signal object the queue does not drive: `r` (object 0) outlet 0 -> `hip~` (object 1) inlet 0'

# signal binops
e98a_reroute_fanin_ident_first-hvcc:
	refused $@ $^ '*~ (object 2) reaches a fan-in at dac~ (object 5) through the identity object 1 reduced before it: hvcc appends the re-routed connection at that moment, and the order of that sum is not verified'

e98b_mul_into_dead_lop-hvcc:
	refused $@ $^ '*~ (object 1) feeds lop~ (object 2) which has no outgoing edge: whether hvcc keeps that dead object before fma_replacement is not verified (only a `snapshot~` and a binop are)'

pw27_deleted_mul_left-hvcc:
	refused $@ $^ '`*~` (object 1) is deleted by hvcc with its connections (its k is 0 and nothing is connected to its right inlet): the effect on object 2 inlet 0 (pow~) is not modelled'

pw30_arg_plus_sig-hvcc:
	refused $@ $^ 'pow~ (object 2) has a scalar arg 2 AND a connection into inlet 1 (from object 1): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

pw31_mixed_right-hvcc:
	refused $@ $^ '`pow~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

pw32_mixed_left-hvcc:
	refused $@ $^ '`pow~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

pw33_inlet2-hvcc:
	refused $@ $^ '`pow~` (object 2) has no inlet 2: object 1 is connected to it, but a heavy `pow` has 2 inlets (0, 1) and hv2ir rejects a connection into an out-of-range let'

f99b_a01-hvcc:
	refused $@ $^ '`*~` (object 2): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

f99b_a02-hvcc:
	refused $@ $^ '`*~` (object 3): a signal binop inlet has both a signal and a control connection (hvcc rejects it: "A binary operator cannot have both a signal and control connection to the same inlet")'

f99b_c03-hvcc:
	refused $@ $^ '`pd @hv_obj __neg~f`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

# hvcc IR boxes
phvir_sig-hvcc:
	refused $@ $^ '`pd @hv_obj __rpole~f`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_ctl-hvcc:
	refused $@ $^ '`pd @hv_obj var`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_args-hvcc:
	refused $@ $^ '`pd @hv_obj table phvir_buf 1024`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_nested-hvcc:
	refused $@ $^ '`pd @hv_obj __gt~f 0.5`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_two-hvcc:
	refused $@ $^ '`pd @hv_obj __delay`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

phvir_abs-hvcc:
	refused $@ $^ '`pd @hv_obj __samphold~f`: an hvcc IR object, not a Pd object: pdlang compiles Pd patches, not hvcc'"'"'s internal IR (a `pd @hv_obj` box is supported only as hvcc'"'"'s `log2` / `log10`)'

# the run-time control queue
h100_hsl_shared_recv-hvcc:
	refused $@ $^ '*~ (object 3) has no scalar arg and no signal on inlet 1: sig~ (object 5) inlet 0 is connected (from object 0); sig~ has only a control inlet (runtime value), out of the signal-graph scope'

h100_del_extra_args-hvcc:
	refused $@ $^ '`del` (object 1): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `del` takes at most 1 creation arg(s) in hvcc'"'"'s libs/pd/del.pd'

# signal sub-patches
s101_c2-hvcc:
	refused $@ $^ '*~ (object 7) has no scalar arg and no signal on inlet 1: sig~ (node 1048587) inlet 0 is connected (from object 6); sig~ has only a control inlet (runtime value), out of the signal-graph scope'

# control tables
t101_set-hvcc:
	refused $@ $^ '`tabwrite~` (object 3): a `set` message into `tabwrite~` (hvcc re-targets `__tabwrite_stoppable~f` and re-reads the table'"'"'s size at run time) is not supported in hvcc mode'
