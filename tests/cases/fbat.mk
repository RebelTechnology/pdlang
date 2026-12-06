# The forms batches' probes that reach a line of pdlang no other row reaches: each patch is a verbatim copy of a probe
# the 19 forms batches wrote (docs/FORMS.md; their probes, scripts and results are in history at 3539ec72,
# `git show 3539ec72:harness/forms/probes/<probe>.pd`), named `fbat-<probe>`. The batches compiled them, as irdiff's
# driver kind did, with `--host-receive-all` (this family's RECEIVE_ALL argument), and each probe here reaches
# compiler lines the other rows did not (tests/README.md "Coverage"). Per probe: its `-libpd` and `-pdlang` rows,
# against libpd's golden (`exact`, and `trace`, or `trace-except` with the console post Pd makes and pdlang does not)
# when the mode compiles the patch, else `refused` with today's diagnostic; and an `-hvcc` row where the hvcc-mode
# compile reaches such a line: against hvcc's own C (golden/hvcc/) when it compiles, `warned` with its warning when
# hvcc's C cannot render it (f72_pi18: hvcc's `__delay` asserts), else `refused`. Each check below exact has its
# tests/deviations.tsv line. A reworded diagnostic fails its row: update the text here, never the patch. The comment
# above each rule names the probe and its first box.

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments").
RECEIVE_ALL.fbat := 1

# f72_sw09: [swap]
fbat-f72_sw09-libpd fbat-f72_sw09-pdlang:
	refused $@ $^ '`swap` (object 0): a symbol message into `swap`, which takes numbers (vanilla Pd posts "no method for" the symbol or "inlet: expected '"'"'float'"'"' but got '"'"'symbol'"'"'" and the box does nothing), is not lowered'

# f82_rd20: [osc~ 300]
fbat-f82_rd20-libpd fbat-f82_rd20-pdlang: golden/libpd/fbat-f82_rd20.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f82_rd20-hvcc:
	refused $@ $^ 'delread~ (object 2) has an incoming edge (from object 3 into inlet 1): runtime delay-time messages are not supported (no control scheduler)'

# f71_ln06: [line]
fbat-f71_ln06-libpd fbat-f71_ln06-pdlang: golden/libpd/fbat-f71_ln06.out
	exact $@ $^
	trace $@ $^

# f72_tm11: [timer 5]
fbat-f72_tm11-libpd fbat-f72_tm11-pdlang:
	refused $@ $^ '`timer` (object 0): a creation tempo / time unit other than 1 millisecond (Pd'"'"'s time units, `parsetimeunits` / `clock_setunit`) is not supported in libpd / pdlang mode: `timer 5 (no unit)`'

# f84_un15: [until]
fbat-f84_un15-libpd fbat-f84_un15-pdlang: golden/libpd/fbat-f84_un15.out
	exact $@ $^
	trace $@ $^

fbat-f84_un15-hvcc:
	refused $@ $^ '`+` (object 2): control message recursion (a message loop) is not supported'

# f83_sn06: [sig~ 1]
fbat-f83_sn06-libpd fbat-f83_sn06-pdlang: golden/libpd/fbat-f83_sn06.out
	exact $@ $^
	trace $@ $^

# f82_sr07: [osc~ 300]
fbat-f82_sr07-libpd fbat-f82_sr07-pdlang: golden/libpd/fbat-f82_sr07.out
	exact $@ $^
	trace-except $@ $^ '^warning: a: multiply defined'

fbat-f82_sr07-hvcc:
	refused $@ $^ 'r~ (object 6) `a` has 3 connected s~: only 1 or 2 sends are verified against hvcc'

# f82_rd21: [osc~ 300]
fbat-f82_rd21-libpd fbat-f82_rd21-pdlang:
	refused $@ $^ 'delread~ (object 2) takes at most two args (<name> <ms>), got 3'

fbat-f82_rd21-hvcc:
	refused $@ $^ 'delread~ (object 2) takes exactly two args (<name> <ms>), got 3'

# f82_rd10: [osc~ 300]
fbat-f82_rd10-libpd fbat-f82_rd10-pdlang:
	refused $@ $^ 'delread~ (object 2) delay time `foo` is not a number'

fbat-f82_rd10-hvcc:
	refused $@ $^ 'delread~ (object 2) delay time `foo` is not a number'

# f72_tm13: [timer]
fbat-f72_tm13-libpd fbat-f72_tm13-pdlang:
	refused $@ $^ '`msg` (object 3): a `tempo` message (Pd'"'"'s run-time time units, `clock_setunit`) is not supported in libpd / pdlang mode: this message box sends it to `timer`'

# f83_ev12: [sig~ 1]
fbat-f83_ev12-libpd fbat-f83_ev12-pdlang:
	refused $@ $^ '`env~` (object 1): class `env~` is not lowered by pdlang yet (a vanilla Pd class)'

fbat-f83_ev12-hvcc:
	refused $@ $^ '`env~` (object 1): class `env~` is not lowered by pdlang; hvcc knows the class (libs/pd/env~.pd), pdlang does not lower it yet'

# f70_add09: [+~ 0]
fbat-f70_add09-libpd fbat-f70_add09-pdlang: golden/libpd/fbat-f70_add09.out
	exact $@ $^
	trace $@ $^

# f72_cl13: [clip foo bar]
fbat-f72_cl13-libpd fbat-f72_cl13-pdlang:
	refused $@ $^ '`clip` (object 0): `clip` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

# f79_ab09: [abs~]
fbat-f79_ab09-libpd fbat-f79_ab09-pdlang:
	refused $@ $^ 'message edge from `msg` (object 6) into the signal-only object `abs~` (object 0) inlet 0: a message edge into a signal-only object is not supported'

# f83_tr16: [tabread]
fbat-f83_tr16-libpd fbat-f83_tr16-pdlang:
	refused $@ $^ '`tabread` (object 1): `tabread` with no table name (Pd'"'"'s box then finds no table) is not lowered in libpd / pdlang mode'

fbat-f83_tr16-hvcc:
	refused $@ $^ '`tabread` (object 1): `tabread` needs a table name (pd2hv: "There is a missing required argument named \"table\"", ERROR_MISSING_REQUIRED_ARGUMENT); hvcc rejects it too'

# f70_phs14: [phasor~ 440]
fbat-f70_phs14-libpd fbat-f70_phs14-pdlang:
	refused $@ $^ 'phasor~ (object 0) inlet 1 (phase reset) is connected: control-rate phase reset is out of scope (from object 1, edge into inlet 1)'

fbat-f70_phs14-hvcc:
	refused $@ $^ 'phasor~ (object 0) inlet 1 (phase reset) is connected: control-rate phase reset is out of scope (from object 1, edge into inlet 1)'

# f83_tr11: [tabread t]
fbat-f83_tr11-libpd fbat-f83_tr11-pdlang: golden/libpd/fbat-f83_tr11.out
	exact $@ $^
	trace-except $@ $^ 'no method for '

# f71_ln07: [line]
fbat-f71_ln07-libpd fbat-f71_ln07-pdlang: golden/libpd/fbat-f71_ln07.out
	exact $@ $^
	trace $@ $^

# f72_pi12: [pipe foo]
fbat-f72_pi12-libpd fbat-f72_pi12-pdlang:
	refused $@ $^ '`pipe` (object 0): a periodic / runtime-timed control object is outside the static loadbang schedule'

fbat-f72_pi12-hvcc:
	refused $@ $^ '`pipe` (object 0): a periodic / runtime-timed control object is outside the static loadbang schedule'

# f81_bq08: [biquad~ 1.5 -0.7 0.2 0.4 0.2 9]
fbat-f81_bq08-libpd fbat-f81_bq08-pdlang: golden/libpd/fbat-f81_bq08.out
	exact $@ $^
	trace $@ $^

fbat-f81_bq08-hvcc:
	refused $@ $^ 'biquad~ (object 0) has 6 creation args; hvcc'"'"'s biquad~ takes five (fb1 fb2 ff1 ff2 ff3) and more is not verified'

# f82_dw11: [osc~ 300]
fbat-f82_dw11-libpd fbat-f82_dw11-pdlang:
	refused $@ $^ 'message edge from `msg` (object 5) into `delwrite~` (object 1) inlet 0: the `clear` message is not lowered (Pd'"'"'s `clear` zeroes the delay line)'

# f82_sr18: [osc~ 300]
fbat-f82_sr18-libpd fbat-f82_sr18-pdlang:
	refused $@ $^ 'r~ (object 2) takes exactly one name argument, got 2'

fbat-f82_sr18-hvcc:
	refused $@ $^ 'r~ (object 2) takes exactly one name argument, got 2'

# f83_tr15: [tabread zz]
fbat-f83_tr15-libpd fbat-f83_tr15-pdlang:
	refused $@ $^ '`tabread` (object 1): `tabread` over table `zz`: no `#X array`, `table` or `array define` of that name in the patch (Pd: "couldn'"'"'t find named array") is not lowered in libpd / pdlang mode'

# f85_lx03: [list foo]
fbat-f85_lx03-libpd fbat-f85_lx03-pdlang:
	refused $@ $^ '`list` (object 0): `list foo`: vanilla Pd has no list function `foo`: it posts "list foo: unknown function" and creates no box (src/x_list.c `list_new`), so pdlang refuses it too'

# f70_line13: [line~]
fbat-f70_line13-libpd fbat-f70_line13-pdlang:
	refused $@ $^ 'signal edge from `sig~` (object 1) into `line~` (object 0) inlet 0: line~ takes only control messages'

fbat-f70_line13-hvcc:
	refused $@ $^ 'signal edge from `sig~` (object 1) into `line~` (object 0) inlet 0: line~ takes only control messages'

# f70_phs15: [phasor~]
fbat-f70_phs15-libpd fbat-f70_phs15-pdlang:
	refused $@ $^ '`phasor~` (object 0): messages into the frequency inlet of a signal-rate phasor~ are not supported'

fbat-f70_phs15-hvcc:
	refused $@ $^ '`phasor~` (object 0): messages into the frequency inlet of a signal-rate phasor~ are not supported'

# f72_hp10: [hip~]
fbat-f72_hp10-libpd fbat-f72_hp10-pdlang:
	refused $@ $^ 'hip~ (object 0) inlet 1 is connected (from object 2); runtime cutoff changes (control inlet 1) are out of the signal-graph scope'

fbat-f72_hp10-hvcc:
	refused $@ $^ 'hip~ (object 0) inlet 1 is connected (from object 2); runtime cutoff changes (control inlet 1) are out of the signal-graph scope'

# f74_dv12: [div foo]
fbat-f74_dv12-libpd fbat-f74_dv12-pdlang:
	refused $@ $^ '`div` (object 0): a control binop needs no creation arg or one number (other args are not verified)'

fbat-f74_dv12-hvcc:
	refused $@ $^ '`div` (object 0): a control binop needs no creation arg or one number (other args are not verified)'

# f79_cl09: [clip~ -0.5 0.5]
fbat-f79_cl09-libpd fbat-f79_cl09-pdlang:
	refused $@ $^ 'clip~ (object 0) control inlet 1 is connected (from object 2); runtime bound changes are out of the signal-graph scope'

fbat-f79_cl09-hvcc:
	refused $@ $^ 'clip~ (object 0) control inlet 1 is connected (from object 2); runtime bound changes are out of the signal-graph scope'

# f79_wr15: [wrap~]
fbat-f79_wr15-libpd fbat-f79_wr15-pdlang: golden/libpd/fbat-f79_wr15.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f79_wr15-hvcc:
	refused $@ $^ 'wrap~ (object 0) inlet 1 is connected (from object 2); hvcc'"'"'s wrap~ has a single signal inlet (0)'

# f81_bq18: [biquad~ 1.5 -0.7 0.2 0.4 0.2]
fbat-f81_bq18-libpd fbat-f81_bq18-pdlang: golden/libpd/fbat-f81_bq18.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f81_bq18-hvcc:
	refused $@ $^ 'biquad~ (object 0) inlet 1 is connected (from object 2); hvcc'"'"'s biquad~ has one inlet (signal in / coefficient list)'

# f81_cp20: [cpole~]
fbat-f81_cp20-libpd fbat-f81_cp20-pdlang: golden/libpd/fbat-f81_cp20.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f81_cp20-hvcc:
	refused $@ $^ 'cpole~ (object 0) inlet 4 is connected (from object 4); hvcc'"'"'s cpole~ has four signal inlets'

# f81_rp20: [rpole~]
fbat-f81_rp20-libpd fbat-f81_rp20-pdlang: golden/libpd/fbat-f81_rp20.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f81_rp20-hvcc:
	refused $@ $^ 'rpole~ (object 0) inlet 2 is connected (from object 3); hvcc'"'"'s rpole~ has two signal inlets (0 = x, 1 = coefficient)'

# f82_dw02: [osc~ 300]
fbat-f82_dw02-libpd fbat-f82_dw02-pdlang:
	refused $@ $^ 'delwrite~ (object 1) has no delay time: `delwrite~ <name> <ms>` is required (hvcc'"'"'s defaults are not verified)'

fbat-f82_dw02-hvcc:
	refused $@ $^ 'delwrite~ (object 1) has no delay time: `delwrite~ <name> <ms>` is required (hvcc'"'"'s defaults are not verified)'

# f82_dw03: [osc~ 300]
fbat-f82_dw03-libpd fbat-f82_dw03-pdlang:
	refused $@ $^ 'delwrite~ (object 1) delay time 0 ms must be a positive finite number (unverified otherwise)'

fbat-f82_dw03-hvcc:
	refused $@ $^ 'delwrite~ (object 1) delay time 0 ms must be a positive finite number (unverified otherwise)'

# f82_dw10: [osc~ 300]
fbat-f82_dw10-libpd fbat-f82_dw10-pdlang:
	refused $@ $^ 'delwrite~ (object 1) table `a` has no delread~ / vd~: not supported (unverified)'

fbat-f82_dw10-hvcc:
	refused $@ $^ 'delwrite~ (object 1) table `a` has no delread~ / vd~: not supported (unverified)'

# f82_dw16: [osc~ 300]
fbat-f82_dw16-libpd fbat-f82_dw16-pdlang: golden/libpd/fbat-f82_dw16.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f82_dw16-hvcc:
	refused $@ $^ 'delwrite~ (object 1) inlet 1 is connected: delwrite~ has one signal inlet'

# f82_vc22: [vcf~ 1]
fbat-f82_vc22-libpd fbat-f82_vc22-pdlang: golden/libpd/fbat-f82_vc22.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f82_vc22-hvcc:
	refused $@ $^ 'vcf~ (object 0) inlet 3 is connected (from object 3); a q message (control inlet 2) is lowered only on the run-time control queue, and vcf~ has three inlets'

# f83_ad08: [adc~ -1]
fbat-f83_ad08-libpd fbat-f83_ad08-pdlang:
	refused $@ $^ 'adc~ (object 0) channel argument `-1` is not an integer (hvcc parses it with int())'

fbat-f83_ad08-hvcc:
	refused $@ $^ 'adc~ (object 0) channel argument `-1` is not an integer (hvcc parses it with int())'

# f83_tr14: [tabread t]
fbat-f83_tr14-libpd fbat-f83_tr14-pdlang:
	refused $@ $^ '`tabread` (object 1): `tabread` with a `set` naming `nosuch`, no table of the patch (message box object 4; Pd posts "nosuch: no such array" on its next float) is not lowered in libpd / pdlang mode'

# f72_pi06: [pipe 100]
fbat-f72_pi06-libpd fbat-f72_pi06-pdlang: golden/libpd/fbat-f72_pi06.out
	exact $@ $^
	trace $@ $^

# f72_pi18: [pipe 100]
fbat-f72_pi18-libpd fbat-f72_pi18-pdlang: golden/libpd/fbat-f72_pi18.out
	exact $@ $^
	trace $@ $^

fbat-f72_pi18-hvcc:
	warned $@ $^ '`pipe` (object 0): more than 8 of its messages can be pending at once'

# f73_rn19: [random foo]
fbat-f73_rn19-libpd fbat-f73_rn19-pdlang:
	refused $@ $^ '`random` (object 0): `random` creation arg 1 is not a number: vanilla Pd does not create the object (bad arguments)'

# f81_cr13: [czero_rev~]
fbat-f81_cr13-libpd fbat-f81_cr13-pdlang: golden/libpd/fbat-f81_cr13.out
	exact $@ $^
	trace $@ $^

fbat-f81_cr13-hvcc:
	refused $@ $^ 'czero_rev~ (object 0) inlet 2 is unconnected: hvcc rewrites the abstraction'"'"'s inner graph for that shape and it is not verified (connect all four signal inlets)'

# f82_d415: [osc~ 300]
fbat-f82_d415-libpd fbat-f82_d415-pdlang: golden/libpd/fbat-f82_d415.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f82_d415-hvcc:
	refused $@ $^ 'delread4~ (object 2) inlet 1 is connected: delread4~ has one signal inlet'

# f82_sr16: [osc~ 300]
fbat-f82_sr16-libpd fbat-f82_sr16-pdlang: golden/libpd/fbat-f82_sr16.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f82_sr16-hvcc:
	refused $@ $^ 's~ (object 1) inlet 1 is connected: signal sends have one inlet'

# f83_ad07: [adc~ 0]
fbat-f83_ad07-libpd fbat-f83_ad07-pdlang:
	refused $@ $^ 'adc~ (object 0) channel 0 is outside 1..64'

fbat-f83_ad07-hvcc:
	refused $@ $^ 'adc~ (object 0) channel 0 is outside 1..64'

# f84_bn12: [bng 15 250 50 0 empty br empty 17 7 0 10 -262144 -1 -1]
fbat-f84_bn12-libpd fbat-f84_bn12-pdlang:
	refused $@ $^ '`bng` (object 0): a bng with a send/receive name is runtime host input / control output'

fbat-f84_bn12-hvcc:
	refused $@ $^ '`bng` (object 0): a bng with a send/receive name is runtime host input / control output'

# f84_lb10: [loadbang]
fbat-f84_lb10-libpd fbat-f84_lb10-pdlang: golden/libpd/fbat-f84_lb10.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f84_lb10-hvcc:
	refused $@ $^ '`loadbang` (object 0): a loadbang / bng with an input (runtime input) is not supported'

# f73_sr25: [r foo]
fbat-f73_sr25-libpd fbat-f73_sr25-pdlang: golden/libpd/fbat-f73_sr25.out
	exact $@ $^
	trace $@ $^

# f79_ab14: [abs~]
fbat-f79_ab14-libpd fbat-f79_ab14-pdlang: golden/libpd/fbat-f79_ab14.out
	exact $@ $^
	trace $@ $^

# f81_bq09: [biquad~ foo]
fbat-f81_bq09-libpd fbat-f81_bq09-pdlang:
	refused $@ $^ 'biquad~ (object 0) arg 1 is not a number (runtime coefficient lists are out of scope)'

fbat-f81_bq09-hvcc:
	refused $@ $^ 'biquad~ (object 0) arg 1 is not a number (runtime coefficient lists are out of scope)'

# f82_dw08: [osc~ 300]
fbat-f82_dw08-libpd fbat-f82_dw08-pdlang: golden/libpd/fbat-f82_dw08.out
	exact $@ $^
	trace $@ $^

fbat-f82_dw08-hvcc: golden/hvcc/fbat-f82_dw08.out
	exact $@ $^
	trace $@ $^

# f83_tb11: [table t 4 @hv_table]
fbat-f83_tb11-libpd fbat-f83_tb11-pdlang: golden/libpd/fbat-f83_tb11.out
	exact $@ $^
	trace $@ $^

# f70_lop10: [lop~ foo]
fbat-f70_lop10-libpd fbat-f70_lop10-pdlang:
	refused $@ $^ 'lop~ (object 0) cutoff arg is not a number'

fbat-f70_lop10-hvcc:
	refused $@ $^ 'lop~ (object 0) cutoff arg is not a number'

# f71_ln16: [line]
fbat-f71_ln16-libpd fbat-f71_ln16-pdlang: golden/libpd/fbat-f71_ln16.out
	exact $@ $^
	trace-except $@ $^ 'no method for '

# f72_hp11: [hip~ foo]
fbat-f72_hp11-libpd fbat-f72_hp11-pdlang:
	refused $@ $^ 'hip~ (object 0) cutoff arg is not a number'

fbat-f72_hp11-hvcc:
	refused $@ $^ 'hip~ (object 0) cutoff arg is not a number'

# f72_pi04: [pipe 100]
fbat-f72_pi04-libpd fbat-f72_pi04-pdlang: golden/libpd/fbat-f72_pi04.out
	exact $@ $^
	trace $@ $^

# f73_rn14: [random 10]
fbat-f73_rn14-libpd fbat-f73_rn14-pdlang: golden/libpd/fbat-f73_rn14.out
	exact $@ $^
	trace-except $@ $^ 'no method for '

# f73_sy06: [symbol]
fbat-f73_sy06-libpd fbat-f73_sy06-pdlang: golden/libpd/fbat-f73_sy06.out
	exact $@ $^
	trace $@ $^

# f73_sy10: [symbol 3]
fbat-f73_sy10-libpd fbat-f73_sy10-pdlang:
	refused $@ $^ '`symbol` (object 0): a `symbol` creation argument that is a nonzero number: vanilla Pd does not create the object (bad arguments)'

# f78_sn10: [stripnote]
fbat-f78_sn10-libpd fbat-f78_sn10-pdlang:
	refused $@ $^ '`stripnote` (object 0): a message whose selector is a run-time symbol into a `trigger` with an outlet other than `a` or `b` (vanilla Pd posts "generic messages can only be converted to '"'"'b'"'"' or '"'"'a'"'"'") is not lowered'

# f79_cl12: [clip~ foo 0.5]
fbat-f79_cl12-libpd fbat-f79_cl12-pdlang:
	refused $@ $^ 'clip~ (object 0) lower ($$1) arg is not a number'

fbat-f79_cl12-hvcc:
	refused $@ $^ 'clip~ (object 0) lower ($$1) arg is not a number'

# f79_cl15: [clip~ -0.5 0.5]
fbat-f79_cl15-libpd fbat-f79_cl15-pdlang: golden/libpd/fbat-f79_cl15.out
	exact $@ $^
	trace-except $@ $^ '^error: inlet: expected '

# f81_bp13: [bp~ 1000 5]
fbat-f81_bp13-libpd fbat-f81_bp13-pdlang:
	refused $@ $^ 'message edge from `msg` (object 4) into the signal-only object `bp~` (object 0) inlet 1: a message edge into a signal-only object is not supported'

fbat-f81_bp13-hvcc:
	refused $@ $^ 'message edge from `msg` (object 4) into the signal-only object `bp~` (object 0) inlet 1: a message edge into a signal-only object is not supported'

# f82_rd19: [osc~ 300]
fbat-f82_rd19-libpd fbat-f82_rd19-pdlang: golden/libpd/fbat-f82_rd19.out
	exact $@ $^
	trace-except $@ $^ '^error: audio signal outlet connected to nonsignal inlet'

# f82_tc02: [osc~ 300]
fbat-f82_tc02-libpd fbat-f82_tc02-pdlang: golden/libpd/fbat-f82_tc02.out
	exact $@ $^
	trace-except $@ $^ '^warning: a: multiply defined'

# f83_th10: [sig~ 1]
fbat-f83_th10-libpd fbat-f83_th10-pdlang:
	refused $@ $^ '`threshold~` (object 5): creation args of a signal -> control object that hvcc'"'"'s libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most four numbers)'

fbat-f83_th10-hvcc:
	refused $@ $^ '`threshold~` (object 5): creation args of a signal -> control object that hvcc'"'"'s libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most four numbers)'

# f83_th21: [sig~ 1]
fbat-f83_th21-libpd fbat-f83_th21-pdlang:
	refused $@ $^ '`threshold~` (object 5): creation args of a signal -> control object that hvcc'"'"'s libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most four numbers)'

fbat-f83_th21-hvcc:
	refused $@ $^ '`threshold~` (object 5): creation args of a signal -> control object that hvcc'"'"'s libs/pd abstraction does not take as numbers (`snapshot~` takes none, `threshold~` at most four numbers)'

# f84_tg15: [tgl 15 0 empty tr empty 17 7 0 10 -262144 -1 -1 0 1]
fbat-f84_tg15-libpd fbat-f84_tg15-pdlang:
	refused $@ $^ '`tgl` (object 0): runtime / host input is outside the static loadbang schedule'

# f85_lt12: [list trim 5]
fbat-f85_lt12-libpd fbat-f85_lt12-pdlang: golden/libpd/fbat-f85_lt12.out
	exact $@ $^
	trace $@ $^

# f70_del14: [delay 1 120 permin]
fbat-f70_del14-libpd fbat-f70_del14-pdlang: golden/libpd/fbat-f70_del14.out
	exact $@ $^
	trace $@ $^

# f70_del15: [delay foo]
fbat-f70_del15-libpd fbat-f70_del15-pdlang:
	refused $@ $^ '`delay` (object 0): the delay time arg is not a number'

fbat-f70_del15-hvcc:
	refused $@ $^ '`delay` (object 0): the delay time arg is not a number'

# f70_flt10: [float foo]
fbat-f70_flt10-libpd fbat-f70_flt10-pdlang:
	refused $@ $^ '`float` (object 0): `float` creation arg 1 is not a number: vanilla Pd does not create the box (its creation arguments are floats: Pd posts "bad arguments for message ..." and "... couldn'"'"'t create", src/m_class.c `pd_typedmess`)'

# f70_osc06: [osc~ foo]
fbat-f70_osc06-libpd fbat-f70_osc06-pdlang:
	refused $@ $^ 'osc~ (object 0) has no numeric freq arg'

fbat-f70_osc06-hvcc:
	refused $@ $^ 'osc~ (object 0) has no numeric freq arg'

# f71_pk16: [pack 0 0]
fbat-f71_pk16-libpd fbat-f71_pk16-pdlang:
	refused $@ $^ '`pack` (object 0): a symbol message into `pack` is not modelled by the static loadbang schedule'

# f71_tr06: [t s]
fbat-f71_tr06-libpd fbat-f71_tr06-pdlang: golden/libpd/fbat-f71_tr06.out
	exact $@ $^
	trace $@ $^

# f72_pi05: [pipe 100]
fbat-f72_pi05-libpd fbat-f72_pi05-pdlang:
	refused $@ $^ '`pipe` (object 0): under -fcompat=libpd or pdlang, a message into `pipe`'"'"'s left inlet other than a bang, a float, a list of floats, `flush` or `clear` (Pd stores a symbol as 0 and refuses any other selector) is not lowered'

# f72_pi15: [pipe 100]
fbat-f72_pi15-libpd fbat-f72_pi15-pdlang: golden/libpd/fbat-f72_pi15.out
	exact $@ $^
	trace-except $@ $^ '^error: inlet: expected '

# f73_rn01: [random]
fbat-f73_rn01-libpd fbat-f73_rn01-pdlang: golden/libpd/fbat-f73_rn01.out
	exact $@ $^
	trace $@ $^

# f73_rn15: [random 10]
fbat-f73_rn15-libpd fbat-f73_rn15-pdlang: golden/libpd/fbat-f73_rn15.out
	exact $@ $^
	trace-except $@ $^ '^error: bad arguments for message '

# f73_sy05: [symbol]
fbat-f73_sy05-libpd fbat-f73_sy05-pdlang: golden/libpd/fbat-f73_sy05.out
	exact $@ $^
	trace $@ $^

# f73_sy08: [symbol foo]
fbat-f73_sy08-libpd fbat-f73_sy08-pdlang:
	refused $@ $^ '`symbol` (object 0): a message other than a symbol into the right inlet of `symbol` (vanilla Pd posts "inlet: expected '"'"'symbol'"'"'") is not lowered'

# f74_dv22: [div -2]
fbat-f74_dv22-libpd fbat-f74_dv22-pdlang: golden/libpd/fbat-f74_dv22.out
	exact $@ $^
	trace $@ $^

# f74_dv27: [div 0]
fbat-f74_dv27-libpd fbat-f74_dv27-pdlang: golden/libpd/fbat-f74_dv27.out
	exact $@ $^
	trace $@ $^

# f74_mo01: [mod]
fbat-f74_mo01-libpd fbat-f74_mo01-pdlang: golden/libpd/fbat-f74_mo01.out
	exact $@ $^
	trace $@ $^

# f74_mo22: [mod -3]
fbat-f74_mo22-libpd fbat-f74_mo22-pdlang: golden/libpd/fbat-f74_mo22.out
	exact $@ $^
	trace $@ $^

# f74_pw30: [pow 0.333333]
fbat-f74_pw30-libpd fbat-f74_pw30-pdlang: golden/libpd/fbat-f74_pw30.out
	exact $@ $^
	trace $@ $^

# f77_ex01: [exp]
fbat-f77_ex01-libpd fbat-f77_ex01-pdlang: golden/libpd/fbat-f77_ex01.out
	exact $@ $^
	trace $@ $^

# f77_wr16: [* 1e+38]
fbat-f77_wr16-libpd fbat-f77_wr16-pdlang:
	refused $@ $^ '`wrap` (object 1): the control binop result Sub(inf, inf) is NaN: its sign / payload is target-defined'

fbat-f77_wr16-hvcc:
	refused $@ $^ '`wrap` (object 1): the control binop result Sub(inf, inf) is NaN: its sign / payload is target-defined'

# f78_mk19: [makenote 100 500]
fbat-f78_mk19-libpd fbat-f78_mk19-pdlang:
	refused $@ $^ '`pipe` (a box the compiler adds): is not a supported control target'

# f78_mk33: [loadbang]
fbat-f78_mk33-libpd fbat-f78_mk33-pdlang: golden/libpd/fbat-f78_mk33.out
	exact $@ $^
	trace $@ $^

fbat-f78_mk33-hvcc: golden/hvcc/fbat-f78_mk33.out
	exact $@ $^
	trace $@ $^

# f79_mn06: [min~ 0.3]
fbat-f79_mn06-libpd fbat-f79_mn06-pdlang:
	refused $@ $^ 'min~ (object 0) has a scalar arg 0.3 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

fbat-f79_mn06-hvcc:
	refused $@ $^ 'min~ (object 0) has a scalar arg 0.3 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

# f79_mx06: [max~ 0.3]
fbat-f79_mx06-libpd fbat-f79_mx06-pdlang:
	refused $@ $^ 'max~ (object 0) has a scalar arg 0.3 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

fbat-f79_mx06-hvcc:
	refused $@ $^ 'max~ (object 0) has a scalar arg 0.3 AND a connection into inlet 1 (from object 2): a signal into the right inlet of a scalar-arg binop is not supported (hvcc rejects it too: `signal outlet connected to nonsignal inlet`; a non-number argument counts as 0)'

# f81_cp07: [cpole~]
fbat-f81_cp07-libpd fbat-f81_cp07-pdlang: golden/libpd/fbat-f81_cp07.out
	exact $@ $^
	trace $@ $^

fbat-f81_cp07-hvcc:
	refused $@ $^ 'cpole~ (object 0) inlet 0 is unconnected: hvcc rewrites the abstraction'"'"'s inner graph for that shape and it is not verified (connect inlet 0)'

# f81_rp07: [rpole~]
fbat-f81_rp07-libpd fbat-f81_rp07-pdlang: golden/libpd/fbat-f81_rp07.out
	exact $@ $^
	trace $@ $^

# f83_da14: [dac~]
fbat-f83_da14-libpd fbat-f83_da14-pdlang:
	refused $@ $^ 'dac~ (object 0) has no connected inlet'

fbat-f83_da14-hvcc:
	refused $@ $^ 'dac~ (object 0) has no connected inlet'

# f83_ev19: [env~ 256]
fbat-f83_ev19-libpd fbat-f83_ev19-pdlang: golden/libpd/fbat-f83_ev19.out
	exact $@ $^
	trace $@ $^

# f83_sn05: [sig~ 1]
fbat-f83_sn05-libpd fbat-f83_sn05-pdlang: golden/libpd/fbat-f83_sn05.out
	exact $@ $^
	trace $@ $^

# f83_sn16: [sig~ 1]
fbat-f83_sn16-libpd fbat-f83_sn16-pdlang:
	refused $@ $^ '`snapshot~` (object 2): a `snapshot~` output that reaches anything but a `print` inlet directly: its value is a run-time signal sample (like `timer`'"'"'s)'

# f83_sn17: [sig~ 1]
fbat-f83_sn17-libpd fbat-f83_sn17-pdlang: golden/libpd/fbat-f83_sn17.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f83_sn17-hvcc:
	refused $@ $^ '`snapshot~` (object 2): has no such inlet on the timed path'

# f83_tb05: [table t -5]
fbat-f83_tb05-libpd fbat-f83_tb05-pdlang:
	refused $@ $^ '`table` (object 0): control table `t`: a `table` size that is not a non-negative integer is not supported (hvcc'"'"'s `int()` reading not verified)'

# f83_tb10: [table]
fbat-f83_tb10-libpd fbat-f83_tb10-pdlang:
	refused $@ $^ '`table` (object 0): class `table` is not lowered by pdlang except as an unconnected box with a name'

fbat-f83_tb10-hvcc:
	refused $@ $^ '`table` (object 0): tables are outside the static loadbang schedule'

# f83_th06: [sig~ 1]
fbat-f83_th06-libpd fbat-f83_th06-pdlang: golden/libpd/fbat-f83_th06.out
	exact $@ $^
	trace $@ $^

# f83_th24: [sig~ 1]
fbat-f83_th24-libpd fbat-f83_th24-pdlang: golden/libpd/fbat-f83_th24.out
	exact $@ $^
	trace $@ $^

fbat-f83_th24-hvcc:
	refused $@ $^ '`threshold~` (object 8): more than one `snapshot~` / more than one `threshold~` in a patch: the order of their outputs within one sample follows hvcc'"'"'s signal-function order, which pdlang does not model'

# f83_tw09: [table t 4]
fbat-f83_tw09-libpd fbat-f83_tw09-pdlang: golden/libpd/fbat-f83_tw09.out
	exact $@ $^
	trace-except $@ $^ 'no method for '

# f83_tw20: [table t 4]
fbat-f83_tw20-libpd fbat-f83_tw20-pdlang:
	refused $@ $^ '`tabwrite` (object 1): `tabwrite` with an argument other than one table name is not lowered in libpd / pdlang mode'

# f84_hs05: [hsl 128 15 0 127 0 1 empty empty empty -2 -8 0 10 -262144 -1 -1 64 1]
fbat-f84_hs05-libpd fbat-f84_hs05-pdlang: golden/libpd/fbat-f84_hs05.out
	exact $@ $^
	trace $@ $^

# f84_sa05: [loadbang]
fbat-f84_sa05-libpd fbat-f84_sa05-pdlang:
	refused $@ $^ '`symbolatom` (object 0): a `symbolatom` is libs/pd/symbolatom.pd = [symbol $$1] with $$1 = the class name (hvcc wires no send / receive for it): a symbol-valued `__var` (it starts as hash(symbolatom)), which pdlang does not lower'

# f84_tg18: [tgl 15 0 empty empty empty 17 7 0 10 -262144 -1 -1 0 1]
fbat-f84_tg18-libpd fbat-f84_tg18-pdlang:
	refused $@ $^ '`tgl` (object 0): has no inlet 1 in hvcc'

# f84_un08: [until]
fbat-f84_un08-libpd fbat-f84_un08-pdlang:
	refused $@ $^ '`until` (object 0): a list of two or more atoms (Pd sends the rest into the right inlet, which posts an inlet error) is not modelled by the static loadbang schedule'

# f85_bg09: [bang~ 5]
fbat-f85_bg09-libpd fbat-f85_bg09-pdlang: golden/libpd/fbat-f85_bg09.out
	exact $@ $^
	trace $@ $^

fbat-f85_bg09-hvcc:
	refused $@ $^ '`bang~` (object 0): creation args of a libs/pd abstraction that pdlang does not verify on the run-time queue path: `bang~` takes at most 0 creation arg(s) in hvcc'"'"'s libs/pd/bang~.pd'

# f85_kn13: [knob 50 0 127]
fbat-f85_kn13-libpd fbat-f85_kn13-pdlang:
	refused $@ $^ '`knob` (object 0): runtime / host input is outside the static loadbang schedule'

# f85_lx08: [list split]
fbat-f85_lx08-libpd fbat-f85_lx08-pdlang: golden/libpd/fbat-f85_lx08.out
	exact $@ $^
	trace-except $@ $^ 'connection failed$$'

fbat-f85_lx08-hvcc:
	refused $@ $^ '`list` (object 0): has no outlet 3 in hvcc'

# f86_bd21: [bendin]
fbat-f86_bd21-libpd fbat-f86_bd21-pdlang:
	refused $@ $^ '`bendin` (object 0): has no inlet 0 in hvcc'

fbat-f86_bd21-hvcc:
	refused $@ $^ '`bendin` (object 0): has no inlet 0 in hvcc'

# f87_ct24: [ctlout]
fbat-f87_ct24-libpd fbat-f87_ct24-pdlang: golden/libpd/fbat-f87_ct24.out
	exact $@ $^
	trace-except $@ $^ 'no method for '

fbat-f87_ct24-hvcc:
	refused $@ $^ '`ctlout` (object 0): a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue'

# f87_no25: [noteout]
fbat-f87_no25-libpd fbat-f87_no25-pdlang: golden/libpd/fbat-f87_no25.out
	exact $@ $^
	trace-except $@ $^ 'expected .float. but got .foo.$$'

fbat-f87_no25-hvcc:
	refused $@ $^ '`noteout` (object 0): a symbol stored by a value object (hvcc stores its hash) is not lowered by the run-time queue'
