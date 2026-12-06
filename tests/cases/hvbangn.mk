# `bang~` with creation arguments. Pd's `bang~` takes none and ignores any (it bangs once per DSP tick); hvcc's
# libs/pd/bang~.pd (`[r __hv_bang~]` and `[loadbang]` into its outlet) writes no `\$k`, so pd2hv ignores every
# argument too and the box bangs at load and after each process() call. pdlang's hvcc mode drops the arguments the
# same way on the run-time queue. Each row checks the audio and the trace vs libpd (the pd modes) or vs hvcc's own C
# (hvcc mode).
# The patches: `bang~ 5` -> `print o0` beside a `sig~ 0` -> `dac~` (phvbn_bg09_dac), and `bang~ 5 7` into an
# `f` x `+ 1` counter -> `print c` beside an `osc~ 440` -> `dac~` (phvbn_bg_ctr2_dac).

phvbn_bg09_dac-libpd phvbn_bg09_dac-pdlang: golden/libpd/phvbn_bg09_dac.out
	exact $@ $^
	trace $@ $^

phvbn_bg09_dac-hvcc: golden/hvcc/phvbn_bg09_dac.out
	exact $@ $^
	trace $@ $^

phvbn_bg_ctr2_dac-libpd phvbn_bg_ctr2_dac-pdlang: golden/libpd/phvbn_bg_ctr2_dac.out
	exact $@ $^
	trace $@ $^

phvbn_bg_ctr2_dac-hvcc: golden/hvcc/phvbn_bg_ctr2_dac.out
	exact $@ $^
	trace $@ $^
