# pdlang's hvcc-mode print probes of the form inventory (harness/forms/), every batch's: `delay`, `metro`,
# `float`; `pack`, `unpack`, `route`, `select`, `trigger`, `moses`, `spigot`, control `line`; `int`, `change`,
# `swap`, control `clip`, `pipe`, `timer`; `random`, `send` / `receive`, `symbol`, `bang`, `print`, control `mtof`;
# the control binops `+ - * / div mod % pow`; the comparisons `> < >= <= == !=` and `min` / `max`; the bitwise /
# logical binops `& | && || << >>` and `atan2`; the unops `abs sqrt exp log sin cos tan atan wrap`; the unit
# conversions `ftom dbtopow dbtorms powtodb rmstodb` and `makenote` / `stripnote`; `snapshot~`, `env~`,
# `threshold~`, `tabread`, `tabwrite`, `table`; `tgl`, `bng`, `floatatom`, `symbolatom`, `nbx`, the sliders,
# radios, `knob`, `cnv`; `loadbang` (its priority in sub-patches and abstractions), `[r __hv_init]`, `until`; `list`
# (every subcommand); the MIDI receivers sent to from inside the patch; `else/knob`; `bitand~`: with and without
# arguments, their cold inlets, lists and edge values), each run from its own loadbang, vs mainline hvcc's own C
# (the hvcc goldens, golden/hvcc/; tests/README.md). Each patch is a verbatim copy of a probe of the forms batches
# (`3539ec72:harness/forms/probes/`, `3539ec72:harness/testdata/forms14-cycle83/`, `forms15-cycle84/`) or of
# harness/testdata/ (`5d0d5ee1:harness/testdata/ctlbin-cycle81/`, `ctllist-cycle44/`,
# `abstractions2-cycle49/`, `cyclone-cycle56/`) and crates/pdlang-codegen/testdata/ (dac-cycle84, init-cycle85); the five abstractions six of them load (f84x_lb, f84x_tg, p85x_hvr, p85x_lbarg, p85x_lbnest) are
# copies beside them under their own names. Every row's trace is line-exact and its audio exact, each also on wasm32
# and thumbv7em (the derived rows); f77_ta12's wasm32 row is judged against hvcc's emcc golden (its WASM_GOLDEN
# argument: tan(5) prints one digit apart in glibc's and emscripten's / wasi-libc's tanf; tests/README.md). Each
# probe but 10 (judged by hvcc alone) had a hand-written trace beside it covering its first ITERS x 1024 frames (1 to
# 100 blocks of 1024), which its golden's trace equals line for line over those frames, but for 27 `env~` /
# `threshold~` / `list store` rows whose prints hvcc times by its process() call (the hand traces ran 1024-frame
# calls, the goldens 64-frame ones);
# the golden renders FRAMES frames, and the two rows whose hand trace ran longer (f72_tm14, 49 blocks, and
# f70_met01, 100) render that long (their -f<N> goldens).

# The arguments of this file's patches (tools/cases.py, tests/README.md "Arguments"), each written only where it
# deviates from the default.
WASM_GOLDEN.hvfctl-f77_ta12 := 1

# `delay` / `del` (batch 1's forms, f70_del*).
hvfctl-f70_del01-hvcc: golden/hvcc/hvfctl-f70_del01.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del02-hvcc: golden/hvcc/hvfctl-f70_del02.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del03-hvcc: golden/hvcc/hvfctl-f70_del03.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del04-hvcc: golden/hvcc/hvfctl-f70_del04.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del05-hvcc: golden/hvcc/hvfctl-f70_del05.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del06-hvcc: golden/hvcc/hvfctl-f70_del06.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del07-hvcc: golden/hvcc/hvfctl-f70_del07.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del08-hvcc: golden/hvcc/hvfctl-f70_del08.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del09-hvcc: golden/hvcc/hvfctl-f70_del09.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del10-hvcc: golden/hvcc/hvfctl-f70_del10.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del11-hvcc: golden/hvcc/hvfctl-f70_del11.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del12-hvcc: golden/hvcc/hvfctl-f70_del12.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del13-hvcc: golden/hvcc/hvfctl-f70_del13.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del16-hvcc: golden/hvcc/hvfctl-f70_del16.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del17-hvcc: golden/hvcc/hvfctl-f70_del17.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_del18-hvcc: golden/hvcc/hvfctl-f70_del18.out
	exact $@ $^
	trace $@ $^

# `metro` (batch 1's forms, f70_met*).
hvfctl-f70_met01-hvcc: golden/hvcc-f102400/hvfctl-f70_met01.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met02-hvcc: golden/hvcc/hvfctl-f70_met02.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met03-hvcc: golden/hvcc/hvfctl-f70_met03.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met04-hvcc: golden/hvcc/hvfctl-f70_met04.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met05-hvcc: golden/hvcc/hvfctl-f70_met05.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met06-hvcc: golden/hvcc/hvfctl-f70_met06.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met07-hvcc: golden/hvcc/hvfctl-f70_met07.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met08-hvcc: golden/hvcc/hvfctl-f70_met08.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met09-hvcc: golden/hvcc/hvfctl-f70_met09.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met10-hvcc: golden/hvcc/hvfctl-f70_met10.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met13-hvcc: golden/hvcc/hvfctl-f70_met13.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met14-hvcc: golden/hvcc/hvfctl-f70_met14.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_met15-hvcc: golden/hvcc/hvfctl-f70_met15.out
	exact $@ $^
	trace $@ $^

# `float` / `f` (batch 1's forms, f70_flt*).
hvfctl-f70_flt01-hvcc: golden/hvcc/hvfctl-f70_flt01.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt02-hvcc: golden/hvcc/hvfctl-f70_flt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt03-hvcc: golden/hvcc/hvfctl-f70_flt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt04-hvcc: golden/hvcc/hvfctl-f70_flt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt05-hvcc: golden/hvcc/hvfctl-f70_flt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt08-hvcc: golden/hvcc/hvfctl-f70_flt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt09-hvcc: golden/hvcc/hvfctl-f70_flt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt14-hvcc: golden/hvcc/hvfctl-f70_flt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f70_flt15-hvcc: golden/hvcc/hvfctl-f70_flt15.out
	exact $@ $^
	trace $@ $^

# `pack` (batch 2's forms, f71_pk*).
hvfctl-f71_pk01-hvcc: golden/hvcc/hvfctl-f71_pk01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk02-hvcc: golden/hvcc/hvfctl-f71_pk02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk03-hvcc: golden/hvcc/hvfctl-f71_pk03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk04-hvcc: golden/hvcc/hvfctl-f71_pk04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk05-hvcc: golden/hvcc/hvfctl-f71_pk05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk06-hvcc: golden/hvcc/hvfctl-f71_pk06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk07-hvcc: golden/hvcc/hvfctl-f71_pk07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk08-hvcc: golden/hvcc/hvfctl-f71_pk08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk09-hvcc: golden/hvcc/hvfctl-f71_pk09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk10-hvcc: golden/hvcc/hvfctl-f71_pk10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk13-hvcc: golden/hvcc/hvfctl-f71_pk13.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk14-hvcc: golden/hvcc/hvfctl-f71_pk14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk15-hvcc: golden/hvcc/hvfctl-f71_pk15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk17-hvcc: golden/hvcc/hvfctl-f71_pk17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk18-hvcc: golden/hvcc/hvfctl-f71_pk18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk19-hvcc: golden/hvcc/hvfctl-f71_pk19.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk20-hvcc: golden/hvcc/hvfctl-f71_pk20.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_pk21-hvcc: golden/hvcc/hvfctl-f71_pk21.out
	exact $@ $^
	trace $@ $^

# `unpack` (batch 2's forms, f71_up*).
hvfctl-f71_up02-hvcc: golden/hvcc/hvfctl-f71_up02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up03-hvcc: golden/hvcc/hvfctl-f71_up03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up04-hvcc: golden/hvcc/hvfctl-f71_up04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up05-hvcc: golden/hvcc/hvfctl-f71_up05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up06-hvcc: golden/hvcc/hvfctl-f71_up06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up07-hvcc: golden/hvcc/hvfctl-f71_up07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up08-hvcc: golden/hvcc/hvfctl-f71_up08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up09-hvcc: golden/hvcc/hvfctl-f71_up09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up10-hvcc: golden/hvcc/hvfctl-f71_up10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up11-hvcc: golden/hvcc/hvfctl-f71_up11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up12-hvcc: golden/hvcc/hvfctl-f71_up12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_up13-hvcc: golden/hvcc/hvfctl-f71_up13.out
	exact $@ $^
	trace $@ $^

# `route` (batch 2's forms, f71_rt*).
hvfctl-f71_rt02-hvcc: golden/hvcc/hvfctl-f71_rt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt03-hvcc: golden/hvcc/hvfctl-f71_rt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt04-hvcc: golden/hvcc/hvfctl-f71_rt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt05-hvcc: golden/hvcc/hvfctl-f71_rt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt06-hvcc: golden/hvcc/hvfctl-f71_rt06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt07-hvcc: golden/hvcc/hvfctl-f71_rt07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt08-hvcc: golden/hvcc/hvfctl-f71_rt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt09-hvcc: golden/hvcc/hvfctl-f71_rt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt10-hvcc: golden/hvcc/hvfctl-f71_rt10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt11-hvcc: golden/hvcc/hvfctl-f71_rt11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt12-hvcc: golden/hvcc/hvfctl-f71_rt12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt14-hvcc: golden/hvcc/hvfctl-f71_rt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt15-hvcc: golden/hvcc/hvfctl-f71_rt15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt17-hvcc: golden/hvcc/hvfctl-f71_rt17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt18-hvcc: golden/hvcc/hvfctl-f71_rt18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt19-hvcc: golden/hvcc/hvfctl-f71_rt19.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_rt20-hvcc: golden/hvcc/hvfctl-f71_rt20.out
	exact $@ $^
	trace $@ $^

# `select` / `sel` (batch 2's forms, f71_se*).
hvfctl-f71_se02-hvcc: golden/hvcc/hvfctl-f71_se02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se03-hvcc: golden/hvcc/hvfctl-f71_se03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se04-hvcc: golden/hvcc/hvfctl-f71_se04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se05-hvcc: golden/hvcc/hvfctl-f71_se05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se06-hvcc: golden/hvcc/hvfctl-f71_se06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se07-hvcc: golden/hvcc/hvfctl-f71_se07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se08-hvcc: golden/hvcc/hvfctl-f71_se08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se09-hvcc: golden/hvcc/hvfctl-f71_se09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se10-hvcc: golden/hvcc/hvfctl-f71_se10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se11-hvcc: golden/hvcc/hvfctl-f71_se11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se14-hvcc: golden/hvcc/hvfctl-f71_se14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se15-hvcc: golden/hvcc/hvfctl-f71_se15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se16-hvcc: golden/hvcc/hvfctl-f71_se16.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se17-hvcc: golden/hvcc/hvfctl-f71_se17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se18-hvcc: golden/hvcc/hvfctl-f71_se18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_se19-hvcc: golden/hvcc/hvfctl-f71_se19.out
	exact $@ $^
	trace $@ $^

# `trigger` / `t` (batch 2's forms, f71_tr*).
hvfctl-f71_tr01-hvcc: golden/hvcc/hvfctl-f71_tr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr02-hvcc: golden/hvcc/hvfctl-f71_tr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr03-hvcc: golden/hvcc/hvfctl-f71_tr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr04-hvcc: golden/hvcc/hvfctl-f71_tr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr05-hvcc: golden/hvcc/hvfctl-f71_tr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr09-hvcc: golden/hvcc/hvfctl-f71_tr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr10-hvcc: golden/hvcc/hvfctl-f71_tr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr14-hvcc: golden/hvcc/hvfctl-f71_tr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr15-hvcc: golden/hvcc/hvfctl-f71_tr15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr17-hvcc: golden/hvcc/hvfctl-f71_tr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr18-hvcc: golden/hvcc/hvfctl-f71_tr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_tr19-hvcc: golden/hvcc/hvfctl-f71_tr19.out
	exact $@ $^
	trace $@ $^

# `moses` (batch 2's forms, f71_mo*).
hvfctl-f71_mo01-hvcc: golden/hvcc/hvfctl-f71_mo01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo02-hvcc: golden/hvcc/hvfctl-f71_mo02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo03-hvcc: golden/hvcc/hvfctl-f71_mo03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo04-hvcc: golden/hvcc/hvfctl-f71_mo04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo05-hvcc: golden/hvcc/hvfctl-f71_mo05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo06-hvcc: golden/hvcc/hvfctl-f71_mo06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo07-hvcc: golden/hvcc/hvfctl-f71_mo07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo08-hvcc: golden/hvcc/hvfctl-f71_mo08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo10-hvcc: golden/hvcc/hvfctl-f71_mo10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo11-hvcc: golden/hvcc/hvfctl-f71_mo11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo12-hvcc: golden/hvcc/hvfctl-f71_mo12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo14-hvcc: golden/hvcc/hvfctl-f71_mo14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo15-hvcc: golden/hvcc/hvfctl-f71_mo15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_mo16-hvcc: golden/hvcc/hvfctl-f71_mo16.out
	exact $@ $^
	trace $@ $^

# `spigot` (batch 2's forms, f71_sp*).
hvfctl-f71_sp01-hvcc: golden/hvcc/hvfctl-f71_sp01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp02-hvcc: golden/hvcc/hvfctl-f71_sp02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp03-hvcc: golden/hvcc/hvfctl-f71_sp03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp04-hvcc: golden/hvcc/hvfctl-f71_sp04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp05-hvcc: golden/hvcc/hvfctl-f71_sp05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp06-hvcc: golden/hvcc/hvfctl-f71_sp06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp07-hvcc: golden/hvcc/hvfctl-f71_sp07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp08-hvcc: golden/hvcc/hvfctl-f71_sp08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp09-hvcc: golden/hvcc/hvfctl-f71_sp09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp10-hvcc: golden/hvcc/hvfctl-f71_sp10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp12-hvcc: golden/hvcc/hvfctl-f71_sp12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp13-hvcc: golden/hvcc/hvfctl-f71_sp13.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp14-hvcc: golden/hvcc/hvfctl-f71_sp14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_sp15-hvcc: golden/hvcc/hvfctl-f71_sp15.out
	exact $@ $^
	trace $@ $^

# Control `line` (batch 2's forms, f71_ln*).
hvfctl-f71_ln01-hvcc: golden/hvcc/hvfctl-f71_ln01.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln02-hvcc: golden/hvcc/hvfctl-f71_ln02.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln03-hvcc: golden/hvcc/hvfctl-f71_ln03.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln04-hvcc: golden/hvcc/hvfctl-f71_ln04.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln05-hvcc: golden/hvcc/hvfctl-f71_ln05.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln06-hvcc: golden/hvcc/hvfctl-f71_ln06.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln07-hvcc: golden/hvcc/hvfctl-f71_ln07.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln08-hvcc: golden/hvcc/hvfctl-f71_ln08.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln09-hvcc: golden/hvcc/hvfctl-f71_ln09.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln10-hvcc: golden/hvcc/hvfctl-f71_ln10.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln11-hvcc: golden/hvcc/hvfctl-f71_ln11.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln12-hvcc: golden/hvcc/hvfctl-f71_ln12.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln13-hvcc: golden/hvcc/hvfctl-f71_ln13.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln14-hvcc: golden/hvcc/hvfctl-f71_ln14.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln15-hvcc: golden/hvcc/hvfctl-f71_ln15.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln16-hvcc: golden/hvcc/hvfctl-f71_ln16.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln17-hvcc: golden/hvcc/hvfctl-f71_ln17.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln18-hvcc: golden/hvcc/hvfctl-f71_ln18.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln19-hvcc: golden/hvcc/hvfctl-f71_ln19.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln20-hvcc: golden/hvcc/hvfctl-f71_ln20.out
	exact $@ $^
	trace $@ $^

hvfctl-f71_ln21-hvcc: golden/hvcc/hvfctl-f71_ln21.out
	exact $@ $^
	trace $@ $^

# `int` / `i` (batch 3's forms, f72_in*).
hvfctl-f72_in01-hvcc: golden/hvcc/hvfctl-f72_in01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in02-hvcc: golden/hvcc/hvfctl-f72_in02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in03-hvcc: golden/hvcc/hvfctl-f72_in03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in04-hvcc: golden/hvcc/hvfctl-f72_in04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in05-hvcc: golden/hvcc/hvfctl-f72_in05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in06-hvcc: golden/hvcc/hvfctl-f72_in06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in07-hvcc: golden/hvcc/hvfctl-f72_in07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in08-hvcc: golden/hvcc/hvfctl-f72_in08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in09-hvcc: golden/hvcc/hvfctl-f72_in09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in11-hvcc: golden/hvcc/hvfctl-f72_in11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in12-hvcc: golden/hvcc/hvfctl-f72_in12.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in15-hvcc: golden/hvcc/hvfctl-f72_in15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in16-hvcc: golden/hvcc/hvfctl-f72_in16.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_in18-hvcc: golden/hvcc/hvfctl-f72_in18.out
	exact $@ $^
	trace $@ $^

# `change` (batch 3's forms, f72_ch*).
hvfctl-f72_ch01-hvcc: golden/hvcc/hvfctl-f72_ch01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch02-hvcc: golden/hvcc/hvfctl-f72_ch02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch03-hvcc: golden/hvcc/hvfctl-f72_ch03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch04-hvcc: golden/hvcc/hvfctl-f72_ch04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch05-hvcc: golden/hvcc/hvfctl-f72_ch05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch06-hvcc: golden/hvcc/hvfctl-f72_ch06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch07-hvcc: golden/hvcc/hvfctl-f72_ch07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch08-hvcc: golden/hvcc/hvfctl-f72_ch08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch09-hvcc: golden/hvcc/hvfctl-f72_ch09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch10-hvcc: golden/hvcc/hvfctl-f72_ch10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch11-hvcc: golden/hvcc/hvfctl-f72_ch11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch14-hvcc: golden/hvcc/hvfctl-f72_ch14.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch15-hvcc: golden/hvcc/hvfctl-f72_ch15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_ch16-hvcc: golden/hvcc/hvfctl-f72_ch16.out
	exact $@ $^
	trace $@ $^

# `swap` (batch 3's forms, f72_sw*).
hvfctl-f72_sw01-hvcc: golden/hvcc/hvfctl-f72_sw01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw02-hvcc: golden/hvcc/hvfctl-f72_sw02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw03-hvcc: golden/hvcc/hvfctl-f72_sw03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw04-hvcc: golden/hvcc/hvfctl-f72_sw04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw05-hvcc: golden/hvcc/hvfctl-f72_sw05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw06-hvcc: golden/hvcc/hvfctl-f72_sw06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw07-hvcc: golden/hvcc/hvfctl-f72_sw07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw08-hvcc: golden/hvcc/hvfctl-f72_sw08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw10-hvcc: golden/hvcc/hvfctl-f72_sw10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw13-hvcc: golden/hvcc/hvfctl-f72_sw13.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw14-hvcc: golden/hvcc/hvfctl-f72_sw14.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_sw15-hvcc: golden/hvcc/hvfctl-f72_sw15.out
	exact $@ $^
	trace $@ $^

# Control `clip` (batch 3's forms, f72_cl*).
hvfctl-f72_cl01-hvcc: golden/hvcc/hvfctl-f72_cl01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl02-hvcc: golden/hvcc/hvfctl-f72_cl02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl03-hvcc: golden/hvcc/hvfctl-f72_cl03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl04-hvcc: golden/hvcc/hvfctl-f72_cl04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl05-hvcc: golden/hvcc/hvfctl-f72_cl05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl06-hvcc: golden/hvcc/hvfctl-f72_cl06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl07-hvcc: golden/hvcc/hvfctl-f72_cl07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl08-hvcc: golden/hvcc/hvfctl-f72_cl08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl09-hvcc: golden/hvcc/hvfctl-f72_cl09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl10-hvcc: golden/hvcc/hvfctl-f72_cl10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl11-hvcc: golden/hvcc/hvfctl-f72_cl11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl12-hvcc: golden/hvcc/hvfctl-f72_cl12.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl15-hvcc: golden/hvcc/hvfctl-f72_cl15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl16-hvcc: golden/hvcc/hvfctl-f72_cl16.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_cl17-hvcc: golden/hvcc/hvfctl-f72_cl17.out
	exact $@ $^
	trace $@ $^

# `pipe` (batch 3's forms, f72_pi*).
hvfctl-f72_pi01-hvcc: golden/hvcc/hvfctl-f72_pi01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi02-hvcc: golden/hvcc/hvfctl-f72_pi02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi03-hvcc: golden/hvcc/hvfctl-f72_pi03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi04-hvcc: golden/hvcc/hvfctl-f72_pi04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi05-hvcc: golden/hvcc/hvfctl-f72_pi05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi06-hvcc: golden/hvcc/hvfctl-f72_pi06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi07-hvcc: golden/hvcc/hvfctl-f72_pi07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi08-hvcc: golden/hvcc/hvfctl-f72_pi08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi09-hvcc: golden/hvcc/hvfctl-f72_pi09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi10-hvcc: golden/hvcc/hvfctl-f72_pi10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi11-hvcc: golden/hvcc/hvfctl-f72_pi11.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi13-hvcc: golden/hvcc/hvfctl-f72_pi13.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi15-hvcc: golden/hvcc/hvfctl-f72_pi15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi16-hvcc: golden/hvcc/hvfctl-f72_pi16.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi17-hvcc: golden/hvcc/hvfctl-f72_pi17.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi19-hvcc: golden/hvcc/hvfctl-f72_pi19.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi21-hvcc: golden/hvcc/hvfctl-f72_pi21.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi22-hvcc: golden/hvcc/hvfctl-f72_pi22.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi23-hvcc: golden/hvcc/hvfctl-f72_pi23.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_pi24-hvcc: golden/hvcc/hvfctl-f72_pi24.out
	exact $@ $^
	trace $@ $^

# `timer` (batch 3's forms, f72_tm*).
hvfctl-f72_tm01-hvcc: golden/hvcc/hvfctl-f72_tm01.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm02-hvcc: golden/hvcc/hvfctl-f72_tm02.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm03-hvcc: golden/hvcc/hvfctl-f72_tm03.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm04-hvcc: golden/hvcc/hvfctl-f72_tm04.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm05-hvcc: golden/hvcc/hvfctl-f72_tm05.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm06-hvcc: golden/hvcc/hvfctl-f72_tm06.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm07-hvcc: golden/hvcc/hvfctl-f72_tm07.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm08-hvcc: golden/hvcc/hvfctl-f72_tm08.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm09-hvcc: golden/hvcc/hvfctl-f72_tm09.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm10-hvcc: golden/hvcc/hvfctl-f72_tm10.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm12-hvcc: golden/hvcc/hvfctl-f72_tm12.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm13-hvcc: golden/hvcc/hvfctl-f72_tm13.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm14-hvcc: golden/hvcc-f50176/hvfctl-f72_tm14.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm15-hvcc: golden/hvcc/hvfctl-f72_tm15.out
	exact $@ $^
	trace $@ $^

hvfctl-f72_tm16-hvcc: golden/hvcc/hvfctl-f72_tm16.out
	exact $@ $^
	trace $@ $^

# `random` (batch 4's forms, f73_rn*).
hvfctl-f73_rn03-hvcc: golden/hvcc/hvfctl-f73_rn03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn04-hvcc: golden/hvcc/hvfctl-f73_rn04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn07-hvcc: golden/hvcc/hvfctl-f73_rn07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn08-hvcc: golden/hvcc/hvfctl-f73_rn08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn09-hvcc: golden/hvcc/hvfctl-f73_rn09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn10-hvcc: golden/hvcc/hvfctl-f73_rn10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn11-hvcc: golden/hvcc/hvfctl-f73_rn11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn12-hvcc: golden/hvcc/hvfctl-f73_rn12.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn13-hvcc: golden/hvcc/hvfctl-f73_rn13.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn14-hvcc: golden/hvcc/hvfctl-f73_rn14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn15-hvcc: golden/hvcc/hvfctl-f73_rn15.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn16-hvcc: golden/hvcc/hvfctl-f73_rn16.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn17-hvcc: golden/hvcc/hvfctl-f73_rn17.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn21-hvcc: golden/hvcc/hvfctl-f73_rn21.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn22-hvcc: golden/hvcc/hvfctl-f73_rn22.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn23-hvcc: golden/hvcc/hvfctl-f73_rn23.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_rn24-hvcc: golden/hvcc/hvfctl-f73_rn24.out
	exact $@ $^
	trace $@ $^

# `send` / `s` and `receive` / `r` (batch 4's forms, f73_sr*).
hvfctl-f73_sr01-hvcc: golden/hvcc/hvfctl-f73_sr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr02-hvcc: golden/hvcc/hvfctl-f73_sr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr03-hvcc: golden/hvcc/hvfctl-f73_sr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr04-hvcc: golden/hvcc/hvfctl-f73_sr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr05-hvcc: golden/hvcc/hvfctl-f73_sr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr06-hvcc: golden/hvcc/hvfctl-f73_sr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr07-hvcc: golden/hvcc/hvfctl-f73_sr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr09-hvcc: golden/hvcc/hvfctl-f73_sr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr10-hvcc: golden/hvcc/hvfctl-f73_sr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr11-hvcc: golden/hvcc/hvfctl-f73_sr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr12-hvcc: golden/hvcc/hvfctl-f73_sr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr14-hvcc: golden/hvcc/hvfctl-f73_sr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr17-hvcc: golden/hvcc/hvfctl-f73_sr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr18-hvcc: golden/hvcc/hvfctl-f73_sr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr19-hvcc: golden/hvcc/hvfctl-f73_sr19.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr25-hvcc: golden/hvcc/hvfctl-f73_sr25.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr20-hvcc: golden/hvcc/hvfctl-f73_sr20.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sr24-hvcc: golden/hvcc/hvfctl-f73_sr24.out
	exact $@ $^
	trace $@ $^

# `symbol` (batch 4's forms, f73_sy*).
hvfctl-f73_sy01-hvcc: golden/hvcc/hvfctl-f73_sy01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy04-hvcc: golden/hvcc/hvfctl-f73_sy04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy05-hvcc: golden/hvcc/hvfctl-f73_sy05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy10-hvcc: golden/hvcc/hvfctl-f73_sy10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_sy13-hvcc: golden/hvcc/hvfctl-f73_sy13.out
	exact $@ $^
	trace $@ $^

# `bang` / `b` (batch 4's forms, f73_bg*).
hvfctl-f73_bg01-hvcc: golden/hvcc/hvfctl-f73_bg01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg02-hvcc: golden/hvcc/hvfctl-f73_bg02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg03-hvcc: golden/hvcc/hvfctl-f73_bg03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg04-hvcc: golden/hvcc/hvfctl-f73_bg04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg05-hvcc: golden/hvcc/hvfctl-f73_bg05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg06-hvcc: golden/hvcc/hvfctl-f73_bg06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg07-hvcc: golden/hvcc/hvfctl-f73_bg07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg08-hvcc: golden/hvcc/hvfctl-f73_bg08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg09-hvcc: golden/hvcc/hvfctl-f73_bg09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg10-hvcc: golden/hvcc/hvfctl-f73_bg10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_bg11-hvcc: golden/hvcc/hvfctl-f73_bg11.out
	exact $@ $^
	trace $@ $^

# `print` (batch 4's forms, f73_pr*).
hvfctl-f73_pr01-hvcc: golden/hvcc/hvfctl-f73_pr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr02-hvcc: golden/hvcc/hvfctl-f73_pr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr03-hvcc: golden/hvcc/hvfctl-f73_pr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr04-hvcc: golden/hvcc/hvfctl-f73_pr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr05-hvcc: golden/hvcc/hvfctl-f73_pr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr06-hvcc: golden/hvcc/hvfctl-f73_pr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr07-hvcc: golden/hvcc/hvfctl-f73_pr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr08-hvcc: golden/hvcc/hvfctl-f73_pr08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr09-hvcc: golden/hvcc/hvfctl-f73_pr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr10-hvcc: golden/hvcc/hvfctl-f73_pr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr11-hvcc: golden/hvcc/hvfctl-f73_pr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr12-hvcc: golden/hvcc/hvfctl-f73_pr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr14-hvcc: golden/hvcc/hvfctl-f73_pr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_pr15-hvcc: golden/hvcc/hvfctl-f73_pr15.out
	exact $@ $^
	trace $@ $^

# Control `mtof` (batch 4's forms, f73_mt*).
hvfctl-f73_mt01-hvcc: golden/hvcc/hvfctl-f73_mt01.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt02-hvcc: golden/hvcc/hvfctl-f73_mt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt03-hvcc: golden/hvcc/hvfctl-f73_mt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt04-hvcc: golden/hvcc/hvfctl-f73_mt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt05-hvcc: golden/hvcc/hvfctl-f73_mt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt06-hvcc: golden/hvcc/hvfctl-f73_mt06.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt07-hvcc: golden/hvcc/hvfctl-f73_mt07.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt08-hvcc: golden/hvcc/hvfctl-f73_mt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt09-hvcc: golden/hvcc/hvfctl-f73_mt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt10-hvcc: golden/hvcc/hvfctl-f73_mt10.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt11-hvcc: golden/hvcc/hvfctl-f73_mt11.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt13-hvcc: golden/hvcc/hvfctl-f73_mt13.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt14-hvcc: golden/hvcc/hvfctl-f73_mt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt15-hvcc: golden/hvcc/hvfctl-f73_mt15.out
	exact $@ $^
	trace $@ $^

hvfctl-f73_mt16-hvcc: golden/hvcc/hvfctl-f73_mt16.out
	exact $@ $^
	trace $@ $^

# Control `+` (batch 5's forms, f74_pl*).
hvfctl-f74_pl01-hvcc: golden/hvcc/hvfctl-f74_pl01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl02-hvcc: golden/hvcc/hvfctl-f74_pl02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl03-hvcc: golden/hvcc/hvfctl-f74_pl03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl04-hvcc: golden/hvcc/hvfctl-f74_pl04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl05-hvcc: golden/hvcc/hvfctl-f74_pl05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl06-hvcc: golden/hvcc/hvfctl-f74_pl06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl07-hvcc: golden/hvcc/hvfctl-f74_pl07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl08-hvcc: golden/hvcc/hvfctl-f74_pl08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl09-hvcc: golden/hvcc/hvfctl-f74_pl09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl10-hvcc: golden/hvcc/hvfctl-f74_pl10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl11-hvcc: golden/hvcc/hvfctl-f74_pl11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl14-hvcc: golden/hvcc/hvfctl-f74_pl14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl15-hvcc: golden/hvcc/hvfctl-f74_pl15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl16-hvcc: golden/hvcc/hvfctl-f74_pl16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl17-hvcc: golden/hvcc/hvfctl-f74_pl17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl18-hvcc: golden/hvcc/hvfctl-f74_pl18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl19-hvcc: golden/hvcc/hvfctl-f74_pl19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl20-hvcc: golden/hvcc/hvfctl-f74_pl20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl21-hvcc: golden/hvcc/hvfctl-f74_pl21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl22-hvcc: golden/hvcc/hvfctl-f74_pl22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl25-hvcc: golden/hvcc/hvfctl-f74_pl25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl26-hvcc: golden/hvcc/hvfctl-f74_pl26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl27-hvcc: golden/hvcc/hvfctl-f74_pl27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl28-hvcc: golden/hvcc/hvfctl-f74_pl28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl29-hvcc: golden/hvcc/hvfctl-f74_pl29.out
	exact $@ $^
	trace $@ $^

# Control `-` (batch 5's forms, f74_mi*).
hvfctl-f74_mi01-hvcc: golden/hvcc/hvfctl-f74_mi01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi02-hvcc: golden/hvcc/hvfctl-f74_mi02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi03-hvcc: golden/hvcc/hvfctl-f74_mi03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi04-hvcc: golden/hvcc/hvfctl-f74_mi04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi05-hvcc: golden/hvcc/hvfctl-f74_mi05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi06-hvcc: golden/hvcc/hvfctl-f74_mi06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi07-hvcc: golden/hvcc/hvfctl-f74_mi07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi08-hvcc: golden/hvcc/hvfctl-f74_mi08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi09-hvcc: golden/hvcc/hvfctl-f74_mi09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi10-hvcc: golden/hvcc/hvfctl-f74_mi10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi11-hvcc: golden/hvcc/hvfctl-f74_mi11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi14-hvcc: golden/hvcc/hvfctl-f74_mi14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi15-hvcc: golden/hvcc/hvfctl-f74_mi15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi16-hvcc: golden/hvcc/hvfctl-f74_mi16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi17-hvcc: golden/hvcc/hvfctl-f74_mi17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi18-hvcc: golden/hvcc/hvfctl-f74_mi18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi19-hvcc: golden/hvcc/hvfctl-f74_mi19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi20-hvcc: golden/hvcc/hvfctl-f74_mi20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi21-hvcc: golden/hvcc/hvfctl-f74_mi21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi22-hvcc: golden/hvcc/hvfctl-f74_mi22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi23-hvcc: golden/hvcc/hvfctl-f74_mi23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi25-hvcc: golden/hvcc/hvfctl-f74_mi25.out
	exact $@ $^
	trace $@ $^

# Control `*` (batch 5's forms, f74_ti*).
hvfctl-f74_ti01-hvcc: golden/hvcc/hvfctl-f74_ti01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti02-hvcc: golden/hvcc/hvfctl-f74_ti02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti03-hvcc: golden/hvcc/hvfctl-f74_ti03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti04-hvcc: golden/hvcc/hvfctl-f74_ti04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti05-hvcc: golden/hvcc/hvfctl-f74_ti05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti06-hvcc: golden/hvcc/hvfctl-f74_ti06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti07-hvcc: golden/hvcc/hvfctl-f74_ti07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti08-hvcc: golden/hvcc/hvfctl-f74_ti08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti09-hvcc: golden/hvcc/hvfctl-f74_ti09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti10-hvcc: golden/hvcc/hvfctl-f74_ti10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti11-hvcc: golden/hvcc/hvfctl-f74_ti11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti14-hvcc: golden/hvcc/hvfctl-f74_ti14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti15-hvcc: golden/hvcc/hvfctl-f74_ti15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti16-hvcc: golden/hvcc/hvfctl-f74_ti16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti17-hvcc: golden/hvcc/hvfctl-f74_ti17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti18-hvcc: golden/hvcc/hvfctl-f74_ti18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti19-hvcc: golden/hvcc/hvfctl-f74_ti19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti20-hvcc: golden/hvcc/hvfctl-f74_ti20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti21-hvcc: golden/hvcc/hvfctl-f74_ti21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti22-hvcc: golden/hvcc/hvfctl-f74_ti22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti23-hvcc: golden/hvcc/hvfctl-f74_ti23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti24-hvcc: golden/hvcc/hvfctl-f74_ti24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti25-hvcc: golden/hvcc/hvfctl-f74_ti25.out
	exact $@ $^
	trace $@ $^

# Control `/` (batch 5's forms, f74_ov*).
hvfctl-f74_ov01-hvcc: golden/hvcc/hvfctl-f74_ov01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov02-hvcc: golden/hvcc/hvfctl-f74_ov02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov03-hvcc: golden/hvcc/hvfctl-f74_ov03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov04-hvcc: golden/hvcc/hvfctl-f74_ov04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov05-hvcc: golden/hvcc/hvfctl-f74_ov05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov06-hvcc: golden/hvcc/hvfctl-f74_ov06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov07-hvcc: golden/hvcc/hvfctl-f74_ov07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov08-hvcc: golden/hvcc/hvfctl-f74_ov08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov09-hvcc: golden/hvcc/hvfctl-f74_ov09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov10-hvcc: golden/hvcc/hvfctl-f74_ov10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov11-hvcc: golden/hvcc/hvfctl-f74_ov11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov14-hvcc: golden/hvcc/hvfctl-f74_ov14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov15-hvcc: golden/hvcc/hvfctl-f74_ov15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov16-hvcc: golden/hvcc/hvfctl-f74_ov16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov17-hvcc: golden/hvcc/hvfctl-f74_ov17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov18-hvcc: golden/hvcc/hvfctl-f74_ov18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov19-hvcc: golden/hvcc/hvfctl-f74_ov19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov20-hvcc: golden/hvcc/hvfctl-f74_ov20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov21-hvcc: golden/hvcc/hvfctl-f74_ov21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov22-hvcc: golden/hvcc/hvfctl-f74_ov22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov23-hvcc: golden/hvcc/hvfctl-f74_ov23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov24-hvcc: golden/hvcc/hvfctl-f74_ov24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov25-hvcc: golden/hvcc/hvfctl-f74_ov25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov26-hvcc: golden/hvcc/hvfctl-f74_ov26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov27-hvcc: golden/hvcc/hvfctl-f74_ov27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov28-hvcc: golden/hvcc/hvfctl-f74_ov28.out
	exact $@ $^
	trace $@ $^

# Control `div` (batch 5's forms, f74_dv*).
hvfctl-f74_dv01-hvcc: golden/hvcc/hvfctl-f74_dv01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv02-hvcc: golden/hvcc/hvfctl-f74_dv02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv03-hvcc: golden/hvcc/hvfctl-f74_dv03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv04-hvcc: golden/hvcc/hvfctl-f74_dv04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv05-hvcc: golden/hvcc/hvfctl-f74_dv05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv06-hvcc: golden/hvcc/hvfctl-f74_dv06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv07-hvcc: golden/hvcc/hvfctl-f74_dv07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv08-hvcc: golden/hvcc/hvfctl-f74_dv08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv09-hvcc: golden/hvcc/hvfctl-f74_dv09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv10-hvcc: golden/hvcc/hvfctl-f74_dv10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv11-hvcc: golden/hvcc/hvfctl-f74_dv11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv14-hvcc: golden/hvcc/hvfctl-f74_dv14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv15-hvcc: golden/hvcc/hvfctl-f74_dv15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv16-hvcc: golden/hvcc/hvfctl-f74_dv16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv17-hvcc: golden/hvcc/hvfctl-f74_dv17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv18-hvcc: golden/hvcc/hvfctl-f74_dv18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv19-hvcc: golden/hvcc/hvfctl-f74_dv19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv20-hvcc: golden/hvcc/hvfctl-f74_dv20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv21-hvcc: golden/hvcc/hvfctl-f74_dv21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv22-hvcc: golden/hvcc/hvfctl-f74_dv22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv23-hvcc: golden/hvcc/hvfctl-f74_dv23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv24-hvcc: golden/hvcc/hvfctl-f74_dv24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv25-hvcc: golden/hvcc/hvfctl-f74_dv25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv26-hvcc: golden/hvcc/hvfctl-f74_dv26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv27-hvcc: golden/hvcc/hvfctl-f74_dv27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv28-hvcc: golden/hvcc/hvfctl-f74_dv28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv29-hvcc: golden/hvcc/hvfctl-f74_dv29.out
	exact $@ $^
	trace $@ $^

# Control `mod` (batch 5's forms, f74_mo*).
hvfctl-f74_mo01-hvcc: golden/hvcc/hvfctl-f74_mo01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo02-hvcc: golden/hvcc/hvfctl-f74_mo02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo03-hvcc: golden/hvcc/hvfctl-f74_mo03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo04-hvcc: golden/hvcc/hvfctl-f74_mo04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo05-hvcc: golden/hvcc/hvfctl-f74_mo05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo06-hvcc: golden/hvcc/hvfctl-f74_mo06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo07-hvcc: golden/hvcc/hvfctl-f74_mo07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo08-hvcc: golden/hvcc/hvfctl-f74_mo08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo09-hvcc: golden/hvcc/hvfctl-f74_mo09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo10-hvcc: golden/hvcc/hvfctl-f74_mo10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo11-hvcc: golden/hvcc/hvfctl-f74_mo11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo14-hvcc: golden/hvcc/hvfctl-f74_mo14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo15-hvcc: golden/hvcc/hvfctl-f74_mo15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo16-hvcc: golden/hvcc/hvfctl-f74_mo16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo17-hvcc: golden/hvcc/hvfctl-f74_mo17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo18-hvcc: golden/hvcc/hvfctl-f74_mo18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo19-hvcc: golden/hvcc/hvfctl-f74_mo19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo20-hvcc: golden/hvcc/hvfctl-f74_mo20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo21-hvcc: golden/hvcc/hvfctl-f74_mo21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo22-hvcc: golden/hvcc/hvfctl-f74_mo22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo23-hvcc: golden/hvcc/hvfctl-f74_mo23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo24-hvcc: golden/hvcc/hvfctl-f74_mo24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo25-hvcc: golden/hvcc/hvfctl-f74_mo25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo26-hvcc: golden/hvcc/hvfctl-f74_mo26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo27-hvcc: golden/hvcc/hvfctl-f74_mo27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo28-hvcc: golden/hvcc/hvfctl-f74_mo28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo29-hvcc: golden/hvcc/hvfctl-f74_mo29.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo31-hvcc: golden/hvcc/hvfctl-f74_mo31.out
	exact $@ $^
	trace $@ $^

# Control `%` (batch 5's forms, f74_pc*).
hvfctl-f74_pc01-hvcc: golden/hvcc/hvfctl-f74_pc01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc02-hvcc: golden/hvcc/hvfctl-f74_pc02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc03-hvcc: golden/hvcc/hvfctl-f74_pc03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc04-hvcc: golden/hvcc/hvfctl-f74_pc04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc05-hvcc: golden/hvcc/hvfctl-f74_pc05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc06-hvcc: golden/hvcc/hvfctl-f74_pc06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc07-hvcc: golden/hvcc/hvfctl-f74_pc07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc08-hvcc: golden/hvcc/hvfctl-f74_pc08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc09-hvcc: golden/hvcc/hvfctl-f74_pc09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc10-hvcc: golden/hvcc/hvfctl-f74_pc10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc11-hvcc: golden/hvcc/hvfctl-f74_pc11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc14-hvcc: golden/hvcc/hvfctl-f74_pc14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc15-hvcc: golden/hvcc/hvfctl-f74_pc15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc16-hvcc: golden/hvcc/hvfctl-f74_pc16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc17-hvcc: golden/hvcc/hvfctl-f74_pc17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc18-hvcc: golden/hvcc/hvfctl-f74_pc18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc19-hvcc: golden/hvcc/hvfctl-f74_pc19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc20-hvcc: golden/hvcc/hvfctl-f74_pc20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc21-hvcc: golden/hvcc/hvfctl-f74_pc21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc22-hvcc: golden/hvcc/hvfctl-f74_pc22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc23-hvcc: golden/hvcc/hvfctl-f74_pc23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc24-hvcc: golden/hvcc/hvfctl-f74_pc24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc25-hvcc: golden/hvcc/hvfctl-f74_pc25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc26-hvcc: golden/hvcc/hvfctl-f74_pc26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc27-hvcc: golden/hvcc/hvfctl-f74_pc27.out
	exact $@ $^
	trace $@ $^

# Control `pow` (batch 5's forms, f74_pw*).
hvfctl-f74_pw01-hvcc: golden/hvcc/hvfctl-f74_pw01.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw02-hvcc: golden/hvcc/hvfctl-f74_pw02.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw03-hvcc: golden/hvcc/hvfctl-f74_pw03.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw04-hvcc: golden/hvcc/hvfctl-f74_pw04.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw05-hvcc: golden/hvcc/hvfctl-f74_pw05.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw06-hvcc: golden/hvcc/hvfctl-f74_pw06.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw07-hvcc: golden/hvcc/hvfctl-f74_pw07.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw08-hvcc: golden/hvcc/hvfctl-f74_pw08.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw09-hvcc: golden/hvcc/hvfctl-f74_pw09.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw10-hvcc: golden/hvcc/hvfctl-f74_pw10.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw11-hvcc: golden/hvcc/hvfctl-f74_pw11.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw14-hvcc: golden/hvcc/hvfctl-f74_pw14.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw15-hvcc: golden/hvcc/hvfctl-f74_pw15.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw16-hvcc: golden/hvcc/hvfctl-f74_pw16.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw17-hvcc: golden/hvcc/hvfctl-f74_pw17.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw18-hvcc: golden/hvcc/hvfctl-f74_pw18.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw19-hvcc: golden/hvcc/hvfctl-f74_pw19.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw20-hvcc: golden/hvcc/hvfctl-f74_pw20.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw21-hvcc: golden/hvcc/hvfctl-f74_pw21.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw22-hvcc: golden/hvcc/hvfctl-f74_pw22.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw23-hvcc: golden/hvcc/hvfctl-f74_pw23.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw24-hvcc: golden/hvcc/hvfctl-f74_pw24.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw25-hvcc: golden/hvcc/hvfctl-f74_pw25.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw26-hvcc: golden/hvcc/hvfctl-f74_pw26.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw27-hvcc: golden/hvcc/hvfctl-f74_pw27.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw28-hvcc: golden/hvcc/hvfctl-f74_pw28.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw29-hvcc: golden/hvcc/hvfctl-f74_pw29.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw30-hvcc: golden/hvcc/hvfctl-f74_pw30.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw31-hvcc: golden/hvcc/hvfctl-f74_pw31.out
	exact $@ $^
	trace $@ $^

# Control `>` (batch 6's forms, f75_gt*).
hvfctl-f75_gt01-hvcc: golden/hvcc/hvfctl-f75_gt01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt02-hvcc: golden/hvcc/hvfctl-f75_gt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt03-hvcc: golden/hvcc/hvfctl-f75_gt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt04-hvcc: golden/hvcc/hvfctl-f75_gt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt05-hvcc: golden/hvcc/hvfctl-f75_gt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt06-hvcc: golden/hvcc/hvfctl-f75_gt06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt07-hvcc: golden/hvcc/hvfctl-f75_gt07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt08-hvcc: golden/hvcc/hvfctl-f75_gt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt09-hvcc: golden/hvcc/hvfctl-f75_gt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt10-hvcc: golden/hvcc/hvfctl-f75_gt10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt11-hvcc: golden/hvcc/hvfctl-f75_gt11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt14-hvcc: golden/hvcc/hvfctl-f75_gt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt15-hvcc: golden/hvcc/hvfctl-f75_gt15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt16-hvcc: golden/hvcc/hvfctl-f75_gt16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt17-hvcc: golden/hvcc/hvfctl-f75_gt17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt18-hvcc: golden/hvcc/hvfctl-f75_gt18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt19-hvcc: golden/hvcc/hvfctl-f75_gt19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt20-hvcc: golden/hvcc/hvfctl-f75_gt20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt23-hvcc: golden/hvcc/hvfctl-f75_gt23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt24-hvcc: golden/hvcc/hvfctl-f75_gt24.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt25-hvcc: golden/hvcc/hvfctl-f75_gt25.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt26-hvcc: golden/hvcc/hvfctl-f75_gt26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt27-hvcc: golden/hvcc/hvfctl-f75_gt27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt28-hvcc: golden/hvcc/hvfctl-f75_gt28.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt30-hvcc: golden/hvcc/hvfctl-f75_gt30.out
	exact $@ $^
	trace $@ $^

# Control `<` (batch 6's forms, f75_lt*).
hvfctl-f75_lt01-hvcc: golden/hvcc/hvfctl-f75_lt01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt02-hvcc: golden/hvcc/hvfctl-f75_lt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt03-hvcc: golden/hvcc/hvfctl-f75_lt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt04-hvcc: golden/hvcc/hvfctl-f75_lt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt05-hvcc: golden/hvcc/hvfctl-f75_lt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt06-hvcc: golden/hvcc/hvfctl-f75_lt06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt07-hvcc: golden/hvcc/hvfctl-f75_lt07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt08-hvcc: golden/hvcc/hvfctl-f75_lt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt09-hvcc: golden/hvcc/hvfctl-f75_lt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt10-hvcc: golden/hvcc/hvfctl-f75_lt10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt11-hvcc: golden/hvcc/hvfctl-f75_lt11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt14-hvcc: golden/hvcc/hvfctl-f75_lt14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt15-hvcc: golden/hvcc/hvfctl-f75_lt15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt16-hvcc: golden/hvcc/hvfctl-f75_lt16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt17-hvcc: golden/hvcc/hvfctl-f75_lt17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt18-hvcc: golden/hvcc/hvfctl-f75_lt18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt19-hvcc: golden/hvcc/hvfctl-f75_lt19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt20-hvcc: golden/hvcc/hvfctl-f75_lt20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt23-hvcc: golden/hvcc/hvfctl-f75_lt23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt24-hvcc: golden/hvcc/hvfctl-f75_lt24.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt25-hvcc: golden/hvcc/hvfctl-f75_lt25.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt26-hvcc: golden/hvcc/hvfctl-f75_lt26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt27-hvcc: golden/hvcc/hvfctl-f75_lt27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt28-hvcc: golden/hvcc/hvfctl-f75_lt28.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt30-hvcc: golden/hvcc/hvfctl-f75_lt30.out
	exact $@ $^
	trace $@ $^

# Control `>=` (batch 6's forms, f75_ge*).
hvfctl-f75_ge01-hvcc: golden/hvcc/hvfctl-f75_ge01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge02-hvcc: golden/hvcc/hvfctl-f75_ge02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge03-hvcc: golden/hvcc/hvfctl-f75_ge03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge04-hvcc: golden/hvcc/hvfctl-f75_ge04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge05-hvcc: golden/hvcc/hvfctl-f75_ge05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge06-hvcc: golden/hvcc/hvfctl-f75_ge06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge07-hvcc: golden/hvcc/hvfctl-f75_ge07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge08-hvcc: golden/hvcc/hvfctl-f75_ge08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge09-hvcc: golden/hvcc/hvfctl-f75_ge09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge10-hvcc: golden/hvcc/hvfctl-f75_ge10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge11-hvcc: golden/hvcc/hvfctl-f75_ge11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge14-hvcc: golden/hvcc/hvfctl-f75_ge14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge15-hvcc: golden/hvcc/hvfctl-f75_ge15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge16-hvcc: golden/hvcc/hvfctl-f75_ge16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge17-hvcc: golden/hvcc/hvfctl-f75_ge17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge18-hvcc: golden/hvcc/hvfctl-f75_ge18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge19-hvcc: golden/hvcc/hvfctl-f75_ge19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge20-hvcc: golden/hvcc/hvfctl-f75_ge20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge23-hvcc: golden/hvcc/hvfctl-f75_ge23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge24-hvcc: golden/hvcc/hvfctl-f75_ge24.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge25-hvcc: golden/hvcc/hvfctl-f75_ge25.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge26-hvcc: golden/hvcc/hvfctl-f75_ge26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge27-hvcc: golden/hvcc/hvfctl-f75_ge27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge28-hvcc: golden/hvcc/hvfctl-f75_ge28.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge30-hvcc: golden/hvcc/hvfctl-f75_ge30.out
	exact $@ $^
	trace $@ $^

# Control `<=` (batch 6's forms, f75_le*).
hvfctl-f75_le01-hvcc: golden/hvcc/hvfctl-f75_le01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le02-hvcc: golden/hvcc/hvfctl-f75_le02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le03-hvcc: golden/hvcc/hvfctl-f75_le03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le04-hvcc: golden/hvcc/hvfctl-f75_le04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le05-hvcc: golden/hvcc/hvfctl-f75_le05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le06-hvcc: golden/hvcc/hvfctl-f75_le06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le07-hvcc: golden/hvcc/hvfctl-f75_le07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le08-hvcc: golden/hvcc/hvfctl-f75_le08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le09-hvcc: golden/hvcc/hvfctl-f75_le09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le10-hvcc: golden/hvcc/hvfctl-f75_le10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le11-hvcc: golden/hvcc/hvfctl-f75_le11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le14-hvcc: golden/hvcc/hvfctl-f75_le14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le15-hvcc: golden/hvcc/hvfctl-f75_le15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le16-hvcc: golden/hvcc/hvfctl-f75_le16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le17-hvcc: golden/hvcc/hvfctl-f75_le17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le18-hvcc: golden/hvcc/hvfctl-f75_le18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le19-hvcc: golden/hvcc/hvfctl-f75_le19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le20-hvcc: golden/hvcc/hvfctl-f75_le20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le23-hvcc: golden/hvcc/hvfctl-f75_le23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le24-hvcc: golden/hvcc/hvfctl-f75_le24.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le25-hvcc: golden/hvcc/hvfctl-f75_le25.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le26-hvcc: golden/hvcc/hvfctl-f75_le26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le27-hvcc: golden/hvcc/hvfctl-f75_le27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le28-hvcc: golden/hvcc/hvfctl-f75_le28.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le30-hvcc: golden/hvcc/hvfctl-f75_le30.out
	exact $@ $^
	trace $@ $^

# Control `==` (batch 6's forms, f75_eq*).
hvfctl-f75_eq01-hvcc: golden/hvcc/hvfctl-f75_eq01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq02-hvcc: golden/hvcc/hvfctl-f75_eq02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq03-hvcc: golden/hvcc/hvfctl-f75_eq03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq04-hvcc: golden/hvcc/hvfctl-f75_eq04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq05-hvcc: golden/hvcc/hvfctl-f75_eq05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq06-hvcc: golden/hvcc/hvfctl-f75_eq06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq07-hvcc: golden/hvcc/hvfctl-f75_eq07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq08-hvcc: golden/hvcc/hvfctl-f75_eq08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq09-hvcc: golden/hvcc/hvfctl-f75_eq09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq10-hvcc: golden/hvcc/hvfctl-f75_eq10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq11-hvcc: golden/hvcc/hvfctl-f75_eq11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq14-hvcc: golden/hvcc/hvfctl-f75_eq14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq15-hvcc: golden/hvcc/hvfctl-f75_eq15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq16-hvcc: golden/hvcc/hvfctl-f75_eq16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq17-hvcc: golden/hvcc/hvfctl-f75_eq17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq18-hvcc: golden/hvcc/hvfctl-f75_eq18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq19-hvcc: golden/hvcc/hvfctl-f75_eq19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq20-hvcc: golden/hvcc/hvfctl-f75_eq20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq23-hvcc: golden/hvcc/hvfctl-f75_eq23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq24-hvcc: golden/hvcc/hvfctl-f75_eq24.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq25-hvcc: golden/hvcc/hvfctl-f75_eq25.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq26-hvcc: golden/hvcc/hvfctl-f75_eq26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq27-hvcc: golden/hvcc/hvfctl-f75_eq27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq28-hvcc: golden/hvcc/hvfctl-f75_eq28.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq30-hvcc: golden/hvcc/hvfctl-f75_eq30.out
	exact $@ $^
	trace $@ $^

# Control `!=` (batch 6's forms, f75_ne*).
hvfctl-f75_ne01-hvcc: golden/hvcc/hvfctl-f75_ne01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne02-hvcc: golden/hvcc/hvfctl-f75_ne02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne03-hvcc: golden/hvcc/hvfctl-f75_ne03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne04-hvcc: golden/hvcc/hvfctl-f75_ne04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne05-hvcc: golden/hvcc/hvfctl-f75_ne05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne06-hvcc: golden/hvcc/hvfctl-f75_ne06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne07-hvcc: golden/hvcc/hvfctl-f75_ne07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne08-hvcc: golden/hvcc/hvfctl-f75_ne08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne09-hvcc: golden/hvcc/hvfctl-f75_ne09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne10-hvcc: golden/hvcc/hvfctl-f75_ne10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne11-hvcc: golden/hvcc/hvfctl-f75_ne11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne14-hvcc: golden/hvcc/hvfctl-f75_ne14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne15-hvcc: golden/hvcc/hvfctl-f75_ne15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne16-hvcc: golden/hvcc/hvfctl-f75_ne16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne17-hvcc: golden/hvcc/hvfctl-f75_ne17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne18-hvcc: golden/hvcc/hvfctl-f75_ne18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne19-hvcc: golden/hvcc/hvfctl-f75_ne19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne20-hvcc: golden/hvcc/hvfctl-f75_ne20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne23-hvcc: golden/hvcc/hvfctl-f75_ne23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne24-hvcc: golden/hvcc/hvfctl-f75_ne24.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne25-hvcc: golden/hvcc/hvfctl-f75_ne25.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne26-hvcc: golden/hvcc/hvfctl-f75_ne26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne27-hvcc: golden/hvcc/hvfctl-f75_ne27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne28-hvcc: golden/hvcc/hvfctl-f75_ne28.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne30-hvcc: golden/hvcc/hvfctl-f75_ne30.out
	exact $@ $^
	trace $@ $^

# Control `min` (batch 6's forms, f75_mn*).
hvfctl-f75_mn01-hvcc: golden/hvcc/hvfctl-f75_mn01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn02-hvcc: golden/hvcc/hvfctl-f75_mn02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn03-hvcc: golden/hvcc/hvfctl-f75_mn03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn04-hvcc: golden/hvcc/hvfctl-f75_mn04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn05-hvcc: golden/hvcc/hvfctl-f75_mn05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn06-hvcc: golden/hvcc/hvfctl-f75_mn06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn07-hvcc: golden/hvcc/hvfctl-f75_mn07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn08-hvcc: golden/hvcc/hvfctl-f75_mn08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn09-hvcc: golden/hvcc/hvfctl-f75_mn09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn10-hvcc: golden/hvcc/hvfctl-f75_mn10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn11-hvcc: golden/hvcc/hvfctl-f75_mn11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn14-hvcc: golden/hvcc/hvfctl-f75_mn14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn15-hvcc: golden/hvcc/hvfctl-f75_mn15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn16-hvcc: golden/hvcc/hvfctl-f75_mn16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn17-hvcc: golden/hvcc/hvfctl-f75_mn17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn18-hvcc: golden/hvcc/hvfctl-f75_mn18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn19-hvcc: golden/hvcc/hvfctl-f75_mn19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn20-hvcc: golden/hvcc/hvfctl-f75_mn20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn23-hvcc: golden/hvcc/hvfctl-f75_mn23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn26-hvcc: golden/hvcc/hvfctl-f75_mn26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn27-hvcc: golden/hvcc/hvfctl-f75_mn27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn29-hvcc: golden/hvcc/hvfctl-f75_mn29.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mn30-hvcc: golden/hvcc/hvfctl-f75_mn30.out
	exact $@ $^
	trace $@ $^

# Control `max` (batch 6's forms, f75_mx*).
hvfctl-f75_mx01-hvcc: golden/hvcc/hvfctl-f75_mx01.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx02-hvcc: golden/hvcc/hvfctl-f75_mx02.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx03-hvcc: golden/hvcc/hvfctl-f75_mx03.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx04-hvcc: golden/hvcc/hvfctl-f75_mx04.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx05-hvcc: golden/hvcc/hvfctl-f75_mx05.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx06-hvcc: golden/hvcc/hvfctl-f75_mx06.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx07-hvcc: golden/hvcc/hvfctl-f75_mx07.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx08-hvcc: golden/hvcc/hvfctl-f75_mx08.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx09-hvcc: golden/hvcc/hvfctl-f75_mx09.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx10-hvcc: golden/hvcc/hvfctl-f75_mx10.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx11-hvcc: golden/hvcc/hvfctl-f75_mx11.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx14-hvcc: golden/hvcc/hvfctl-f75_mx14.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx15-hvcc: golden/hvcc/hvfctl-f75_mx15.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx16-hvcc: golden/hvcc/hvfctl-f75_mx16.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx17-hvcc: golden/hvcc/hvfctl-f75_mx17.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx18-hvcc: golden/hvcc/hvfctl-f75_mx18.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx19-hvcc: golden/hvcc/hvfctl-f75_mx19.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx20-hvcc: golden/hvcc/hvfctl-f75_mx20.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx23-hvcc: golden/hvcc/hvfctl-f75_mx23.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx26-hvcc: golden/hvcc/hvfctl-f75_mx26.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx27-hvcc: golden/hvcc/hvfctl-f75_mx27.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx29-hvcc: golden/hvcc/hvfctl-f75_mx29.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_mx30-hvcc: golden/hvcc/hvfctl-f75_mx30.out
	exact $@ $^
	trace $@ $^

# Control `&` (batch 7's forms, f76_ba*).
hvfctl-f76_ba01-hvcc: golden/hvcc/hvfctl-f76_ba01.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba02-hvcc: golden/hvcc/hvfctl-f76_ba02.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba03-hvcc: golden/hvcc/hvfctl-f76_ba03.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba04-hvcc: golden/hvcc/hvfctl-f76_ba04.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba05-hvcc: golden/hvcc/hvfctl-f76_ba05.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba06-hvcc: golden/hvcc/hvfctl-f76_ba06.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba07-hvcc: golden/hvcc/hvfctl-f76_ba07.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba08-hvcc: golden/hvcc/hvfctl-f76_ba08.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba09-hvcc: golden/hvcc/hvfctl-f76_ba09.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba10-hvcc: golden/hvcc/hvfctl-f76_ba10.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba11-hvcc: golden/hvcc/hvfctl-f76_ba11.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba14-hvcc: golden/hvcc/hvfctl-f76_ba14.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba15-hvcc: golden/hvcc/hvfctl-f76_ba15.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba16-hvcc: golden/hvcc/hvfctl-f76_ba16.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba17-hvcc: golden/hvcc/hvfctl-f76_ba17.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba18-hvcc: golden/hvcc/hvfctl-f76_ba18.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba19-hvcc: golden/hvcc/hvfctl-f76_ba19.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba20-hvcc: golden/hvcc/hvfctl-f76_ba20.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba23-hvcc: golden/hvcc/hvfctl-f76_ba23.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba24-hvcc: golden/hvcc/hvfctl-f76_ba24.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba25-hvcc: golden/hvcc/hvfctl-f76_ba25.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba26-hvcc: golden/hvcc/hvfctl-f76_ba26.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba27-hvcc: golden/hvcc/hvfctl-f76_ba27.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba28-hvcc: golden/hvcc/hvfctl-f76_ba28.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba29-hvcc: golden/hvcc/hvfctl-f76_ba29.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba32-hvcc: golden/hvcc/hvfctl-f76_ba32.out
	exact $@ $^
	trace $@ $^

# Control `|` (batch 7's forms, f76_bo*).
hvfctl-f76_bo01-hvcc: golden/hvcc/hvfctl-f76_bo01.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo02-hvcc: golden/hvcc/hvfctl-f76_bo02.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo03-hvcc: golden/hvcc/hvfctl-f76_bo03.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo04-hvcc: golden/hvcc/hvfctl-f76_bo04.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo05-hvcc: golden/hvcc/hvfctl-f76_bo05.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo06-hvcc: golden/hvcc/hvfctl-f76_bo06.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo07-hvcc: golden/hvcc/hvfctl-f76_bo07.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo08-hvcc: golden/hvcc/hvfctl-f76_bo08.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo09-hvcc: golden/hvcc/hvfctl-f76_bo09.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo10-hvcc: golden/hvcc/hvfctl-f76_bo10.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo11-hvcc: golden/hvcc/hvfctl-f76_bo11.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo14-hvcc: golden/hvcc/hvfctl-f76_bo14.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo15-hvcc: golden/hvcc/hvfctl-f76_bo15.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo16-hvcc: golden/hvcc/hvfctl-f76_bo16.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo17-hvcc: golden/hvcc/hvfctl-f76_bo17.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo18-hvcc: golden/hvcc/hvfctl-f76_bo18.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo19-hvcc: golden/hvcc/hvfctl-f76_bo19.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo20-hvcc: golden/hvcc/hvfctl-f76_bo20.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo23-hvcc: golden/hvcc/hvfctl-f76_bo23.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo24-hvcc: golden/hvcc/hvfctl-f76_bo24.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo25-hvcc: golden/hvcc/hvfctl-f76_bo25.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo26-hvcc: golden/hvcc/hvfctl-f76_bo26.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo27-hvcc: golden/hvcc/hvfctl-f76_bo27.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo28-hvcc: golden/hvcc/hvfctl-f76_bo28.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo29-hvcc: golden/hvcc/hvfctl-f76_bo29.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo32-hvcc: golden/hvcc/hvfctl-f76_bo32.out
	exact $@ $^
	trace $@ $^

# Control `&&` (batch 7's forms, f76_la*).
hvfctl-f76_la01-hvcc: golden/hvcc/hvfctl-f76_la01.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la02-hvcc: golden/hvcc/hvfctl-f76_la02.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la03-hvcc: golden/hvcc/hvfctl-f76_la03.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la04-hvcc: golden/hvcc/hvfctl-f76_la04.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la05-hvcc: golden/hvcc/hvfctl-f76_la05.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la06-hvcc: golden/hvcc/hvfctl-f76_la06.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la07-hvcc: golden/hvcc/hvfctl-f76_la07.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la08-hvcc: golden/hvcc/hvfctl-f76_la08.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la09-hvcc: golden/hvcc/hvfctl-f76_la09.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la10-hvcc: golden/hvcc/hvfctl-f76_la10.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la11-hvcc: golden/hvcc/hvfctl-f76_la11.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la14-hvcc: golden/hvcc/hvfctl-f76_la14.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la15-hvcc: golden/hvcc/hvfctl-f76_la15.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la16-hvcc: golden/hvcc/hvfctl-f76_la16.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la17-hvcc: golden/hvcc/hvfctl-f76_la17.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la18-hvcc: golden/hvcc/hvfctl-f76_la18.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la19-hvcc: golden/hvcc/hvfctl-f76_la19.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la20-hvcc: golden/hvcc/hvfctl-f76_la20.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la23-hvcc: golden/hvcc/hvfctl-f76_la23.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la24-hvcc: golden/hvcc/hvfctl-f76_la24.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la25-hvcc: golden/hvcc/hvfctl-f76_la25.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la26-hvcc: golden/hvcc/hvfctl-f76_la26.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la27-hvcc: golden/hvcc/hvfctl-f76_la27.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la28-hvcc: golden/hvcc/hvfctl-f76_la28.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la31-hvcc: golden/hvcc/hvfctl-f76_la31.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la32-hvcc: golden/hvcc/hvfctl-f76_la32.out
	exact $@ $^
	trace $@ $^

# Control `||` (batch 7's forms, f76_lo*).
hvfctl-f76_lo01-hvcc: golden/hvcc/hvfctl-f76_lo01.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo02-hvcc: golden/hvcc/hvfctl-f76_lo02.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo03-hvcc: golden/hvcc/hvfctl-f76_lo03.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo04-hvcc: golden/hvcc/hvfctl-f76_lo04.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo05-hvcc: golden/hvcc/hvfctl-f76_lo05.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo06-hvcc: golden/hvcc/hvfctl-f76_lo06.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo07-hvcc: golden/hvcc/hvfctl-f76_lo07.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo08-hvcc: golden/hvcc/hvfctl-f76_lo08.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo09-hvcc: golden/hvcc/hvfctl-f76_lo09.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo10-hvcc: golden/hvcc/hvfctl-f76_lo10.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo11-hvcc: golden/hvcc/hvfctl-f76_lo11.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo14-hvcc: golden/hvcc/hvfctl-f76_lo14.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo15-hvcc: golden/hvcc/hvfctl-f76_lo15.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo16-hvcc: golden/hvcc/hvfctl-f76_lo16.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo17-hvcc: golden/hvcc/hvfctl-f76_lo17.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo18-hvcc: golden/hvcc/hvfctl-f76_lo18.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo19-hvcc: golden/hvcc/hvfctl-f76_lo19.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo20-hvcc: golden/hvcc/hvfctl-f76_lo20.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo23-hvcc: golden/hvcc/hvfctl-f76_lo23.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo24-hvcc: golden/hvcc/hvfctl-f76_lo24.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo25-hvcc: golden/hvcc/hvfctl-f76_lo25.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo26-hvcc: golden/hvcc/hvfctl-f76_lo26.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo27-hvcc: golden/hvcc/hvfctl-f76_lo27.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo28-hvcc: golden/hvcc/hvfctl-f76_lo28.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo30-hvcc: golden/hvcc/hvfctl-f76_lo30.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo31-hvcc: golden/hvcc/hvfctl-f76_lo31.out
	exact $@ $^
	trace $@ $^

# Control `<<` (batch 7's forms, f76_sl*).
hvfctl-f76_sl01-hvcc: golden/hvcc/hvfctl-f76_sl01.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl02-hvcc: golden/hvcc/hvfctl-f76_sl02.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl03-hvcc: golden/hvcc/hvfctl-f76_sl03.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl04-hvcc: golden/hvcc/hvfctl-f76_sl04.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl05-hvcc: golden/hvcc/hvfctl-f76_sl05.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl06-hvcc: golden/hvcc/hvfctl-f76_sl06.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl07-hvcc: golden/hvcc/hvfctl-f76_sl07.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl08-hvcc: golden/hvcc/hvfctl-f76_sl08.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl09-hvcc: golden/hvcc/hvfctl-f76_sl09.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl10-hvcc: golden/hvcc/hvfctl-f76_sl10.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl11-hvcc: golden/hvcc/hvfctl-f76_sl11.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl14-hvcc: golden/hvcc/hvfctl-f76_sl14.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl15-hvcc: golden/hvcc/hvfctl-f76_sl15.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl16-hvcc: golden/hvcc/hvfctl-f76_sl16.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl17-hvcc: golden/hvcc/hvfctl-f76_sl17.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl18-hvcc: golden/hvcc/hvfctl-f76_sl18.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl19-hvcc: golden/hvcc/hvfctl-f76_sl19.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl20-hvcc: golden/hvcc/hvfctl-f76_sl20.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl23-hvcc: golden/hvcc/hvfctl-f76_sl23.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl24-hvcc: golden/hvcc/hvfctl-f76_sl24.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl25-hvcc: golden/hvcc/hvfctl-f76_sl25.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl26-hvcc: golden/hvcc/hvfctl-f76_sl26.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl27-hvcc: golden/hvcc/hvfctl-f76_sl27.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl28-hvcc: golden/hvcc/hvfctl-f76_sl28.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl29-hvcc: golden/hvcc/hvfctl-f76_sl29.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl34-hvcc: golden/hvcc/hvfctl-f76_sl34.out
	exact $@ $^
	trace $@ $^

# Control `>>` (batch 7's forms, f76_sr*).
hvfctl-f76_sr01-hvcc: golden/hvcc/hvfctl-f76_sr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr02-hvcc: golden/hvcc/hvfctl-f76_sr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr03-hvcc: golden/hvcc/hvfctl-f76_sr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr04-hvcc: golden/hvcc/hvfctl-f76_sr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr05-hvcc: golden/hvcc/hvfctl-f76_sr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr06-hvcc: golden/hvcc/hvfctl-f76_sr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr07-hvcc: golden/hvcc/hvfctl-f76_sr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr08-hvcc: golden/hvcc/hvfctl-f76_sr08.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr09-hvcc: golden/hvcc/hvfctl-f76_sr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr10-hvcc: golden/hvcc/hvfctl-f76_sr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr11-hvcc: golden/hvcc/hvfctl-f76_sr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr14-hvcc: golden/hvcc/hvfctl-f76_sr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr15-hvcc: golden/hvcc/hvfctl-f76_sr15.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr16-hvcc: golden/hvcc/hvfctl-f76_sr16.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr17-hvcc: golden/hvcc/hvfctl-f76_sr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr18-hvcc: golden/hvcc/hvfctl-f76_sr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr19-hvcc: golden/hvcc/hvfctl-f76_sr19.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr20-hvcc: golden/hvcc/hvfctl-f76_sr20.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr23-hvcc: golden/hvcc/hvfctl-f76_sr23.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr24-hvcc: golden/hvcc/hvfctl-f76_sr24.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr25-hvcc: golden/hvcc/hvfctl-f76_sr25.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr26-hvcc: golden/hvcc/hvfctl-f76_sr26.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr27-hvcc: golden/hvcc/hvfctl-f76_sr27.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr28-hvcc: golden/hvcc/hvfctl-f76_sr28.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr29-hvcc: golden/hvcc/hvfctl-f76_sr29.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr33-hvcc: golden/hvcc/hvfctl-f76_sr33.out
	exact $@ $^
	trace $@ $^

# Control `atan2` (batch 7's forms, f76_at*).
hvfctl-f76_at01-hvcc: golden/hvcc/hvfctl-f76_at01.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at03-hvcc: golden/hvcc/hvfctl-f76_at03.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at04-hvcc: golden/hvcc/hvfctl-f76_at04.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at05-hvcc: golden/hvcc/hvfctl-f76_at05.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at06-hvcc: golden/hvcc/hvfctl-f76_at06.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at07-hvcc: golden/hvcc/hvfctl-f76_at07.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at08-hvcc: golden/hvcc/hvfctl-f76_at08.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at09-hvcc: golden/hvcc/hvfctl-f76_at09.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at10-hvcc: golden/hvcc/hvfctl-f76_at10.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at11-hvcc: golden/hvcc/hvfctl-f76_at11.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at15-hvcc: golden/hvcc/hvfctl-f76_at15.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at16-hvcc: golden/hvcc/hvfctl-f76_at16.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at17-hvcc: golden/hvcc/hvfctl-f76_at17.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at18-hvcc: golden/hvcc/hvfctl-f76_at18.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at19-hvcc: golden/hvcc/hvfctl-f76_at19.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at20-hvcc: golden/hvcc/hvfctl-f76_at20.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at21-hvcc: golden/hvcc/hvfctl-f76_at21.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at22-hvcc: golden/hvcc/hvfctl-f76_at22.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at23-hvcc: golden/hvcc/hvfctl-f76_at23.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at24-hvcc: golden/hvcc/hvfctl-f76_at24.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at25-hvcc: golden/hvcc/hvfctl-f76_at25.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at26-hvcc: golden/hvcc/hvfctl-f76_at26.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at27-hvcc: golden/hvcc/hvfctl-f76_at27.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at28-hvcc: golden/hvcc/hvfctl-f76_at28.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at29-hvcc: golden/hvcc/hvfctl-f76_at29.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at30-hvcc: golden/hvcc/hvfctl-f76_at30.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at31-hvcc: golden/hvcc/hvfctl-f76_at31.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at32-hvcc: golden/hvcc/hvfctl-f76_at32.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at33-hvcc: golden/hvcc/hvfctl-f76_at33.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at34-hvcc: golden/hvcc/hvfctl-f76_at34.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at36-hvcc: golden/hvcc/hvfctl-f76_at36.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at37-hvcc: golden/hvcc/hvfctl-f76_at37.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at38-hvcc: golden/hvcc/hvfctl-f76_at38.out
	exact $@ $^
	trace $@ $^

# Control `abs` (batch 8's forms, f77_ab*).
hvfctl-f77_ab01-hvcc: golden/hvcc/hvfctl-f77_ab01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab06-hvcc: golden/hvcc/hvfctl-f77_ab06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab07-hvcc: golden/hvcc/hvfctl-f77_ab07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab08-hvcc: golden/hvcc/hvfctl-f77_ab08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab09-hvcc: golden/hvcc/hvfctl-f77_ab09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab10-hvcc: golden/hvcc/hvfctl-f77_ab10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab11-hvcc: golden/hvcc/hvfctl-f77_ab11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab12-hvcc: golden/hvcc/hvfctl-f77_ab12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab13-hvcc: golden/hvcc/hvfctl-f77_ab13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab14-hvcc: golden/hvcc/hvfctl-f77_ab14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab15-hvcc: golden/hvcc/hvfctl-f77_ab15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab16-hvcc: golden/hvcc/hvfctl-f77_ab16.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab17-hvcc: golden/hvcc/hvfctl-f77_ab17.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab19-hvcc: golden/hvcc/hvfctl-f77_ab19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab21-hvcc: golden/hvcc/hvfctl-f77_ab21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab22-hvcc: golden/hvcc/hvfctl-f77_ab22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab23-hvcc: golden/hvcc/hvfctl-f77_ab23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab24-hvcc: golden/hvcc/hvfctl-f77_ab24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ab25-hvcc: golden/hvcc/hvfctl-f77_ab25.out
	exact $@ $^
	trace $@ $^

# Control `sqrt` (batch 8's forms, f77_sq*).
hvfctl-f77_sq01-hvcc: golden/hvcc/hvfctl-f77_sq01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq06-hvcc: golden/hvcc/hvfctl-f77_sq06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq07-hvcc: golden/hvcc/hvfctl-f77_sq07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq08-hvcc: golden/hvcc/hvfctl-f77_sq08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq09-hvcc: golden/hvcc/hvfctl-f77_sq09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq10-hvcc: golden/hvcc/hvfctl-f77_sq10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq11-hvcc: golden/hvcc/hvfctl-f77_sq11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq12-hvcc: golden/hvcc/hvfctl-f77_sq12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq13-hvcc: golden/hvcc/hvfctl-f77_sq13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq14-hvcc: golden/hvcc/hvfctl-f77_sq14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq15-hvcc: golden/hvcc/hvfctl-f77_sq15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq16-hvcc: golden/hvcc/hvfctl-f77_sq16.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq17-hvcc: golden/hvcc/hvfctl-f77_sq17.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq19-hvcc: golden/hvcc/hvfctl-f77_sq19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq21-hvcc: golden/hvcc/hvfctl-f77_sq21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq22-hvcc: golden/hvcc/hvfctl-f77_sq22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq23-hvcc: golden/hvcc/hvfctl-f77_sq23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq24-hvcc: golden/hvcc/hvfctl-f77_sq24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq25-hvcc: golden/hvcc/hvfctl-f77_sq25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq26-hvcc: golden/hvcc/hvfctl-f77_sq26.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_sq27-hvcc: golden/hvcc/hvfctl-f77_sq27.out
	exact $@ $^
	trace $@ $^

# Control `exp` (batch 8's forms, f77_ex*).
hvfctl-f77_ex01-hvcc: golden/hvcc/hvfctl-f77_ex01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex06-hvcc: golden/hvcc/hvfctl-f77_ex06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex07-hvcc: golden/hvcc/hvfctl-f77_ex07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex08-hvcc: golden/hvcc/hvfctl-f77_ex08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex09-hvcc: golden/hvcc/hvfctl-f77_ex09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex10-hvcc: golden/hvcc/hvfctl-f77_ex10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex11-hvcc: golden/hvcc/hvfctl-f77_ex11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex12-hvcc: golden/hvcc/hvfctl-f77_ex12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex13-hvcc: golden/hvcc/hvfctl-f77_ex13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex14-hvcc: golden/hvcc/hvfctl-f77_ex14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex15-hvcc: golden/hvcc/hvfctl-f77_ex15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex16-hvcc: golden/hvcc/hvfctl-f77_ex16.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex17-hvcc: golden/hvcc/hvfctl-f77_ex17.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex19-hvcc: golden/hvcc/hvfctl-f77_ex19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex21-hvcc: golden/hvcc/hvfctl-f77_ex21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex22-hvcc: golden/hvcc/hvfctl-f77_ex22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex23-hvcc: golden/hvcc/hvfctl-f77_ex23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex24-hvcc: golden/hvcc/hvfctl-f77_ex24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex25-hvcc: golden/hvcc/hvfctl-f77_ex25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex26-hvcc: golden/hvcc/hvfctl-f77_ex26.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex27-hvcc: golden/hvcc/hvfctl-f77_ex27.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex28-hvcc: golden/hvcc/hvfctl-f77_ex28.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex29-hvcc: golden/hvcc/hvfctl-f77_ex29.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex30-hvcc: golden/hvcc/hvfctl-f77_ex30.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ex31-hvcc: golden/hvcc/hvfctl-f77_ex31.out
	exact $@ $^
	trace $@ $^

# Control `log` (batch 8's forms, f77_lg*).
hvfctl-f77_lg01-hvcc: golden/hvcc/hvfctl-f77_lg01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg06-hvcc: golden/hvcc/hvfctl-f77_lg06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg07-hvcc: golden/hvcc/hvfctl-f77_lg07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg08-hvcc: golden/hvcc/hvfctl-f77_lg08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg09-hvcc: golden/hvcc/hvfctl-f77_lg09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg10-hvcc: golden/hvcc/hvfctl-f77_lg10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg11-hvcc: golden/hvcc/hvfctl-f77_lg11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg12-hvcc: golden/hvcc/hvfctl-f77_lg12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg13-hvcc: golden/hvcc/hvfctl-f77_lg13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg14-hvcc: golden/hvcc/hvfctl-f77_lg14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg15-hvcc: golden/hvcc/hvfctl-f77_lg15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg16-hvcc: golden/hvcc/hvfctl-f77_lg16.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg17-hvcc: golden/hvcc/hvfctl-f77_lg17.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg19-hvcc: golden/hvcc/hvfctl-f77_lg19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg21-hvcc: golden/hvcc/hvfctl-f77_lg21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg22-hvcc: golden/hvcc/hvfctl-f77_lg22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg23-hvcc: golden/hvcc/hvfctl-f77_lg23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg24-hvcc: golden/hvcc/hvfctl-f77_lg24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg25-hvcc: golden/hvcc/hvfctl-f77_lg25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg26-hvcc: golden/hvcc/hvfctl-f77_lg26.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_lg27-hvcc: golden/hvcc/hvfctl-f77_lg27.out
	exact $@ $^
	trace $@ $^

# Control `sin` (batch 8's forms, f77_si*).
hvfctl-f77_si01-hvcc: golden/hvcc/hvfctl-f77_si01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si06-hvcc: golden/hvcc/hvfctl-f77_si06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si07-hvcc: golden/hvcc/hvfctl-f77_si07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si08-hvcc: golden/hvcc/hvfctl-f77_si08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si09-hvcc: golden/hvcc/hvfctl-f77_si09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si10-hvcc: golden/hvcc/hvfctl-f77_si10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si11-hvcc: golden/hvcc/hvfctl-f77_si11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si12-hvcc: golden/hvcc/hvfctl-f77_si12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si13-hvcc: golden/hvcc/hvfctl-f77_si13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si14-hvcc: golden/hvcc/hvfctl-f77_si14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si15-hvcc: golden/hvcc/hvfctl-f77_si15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si19-hvcc: golden/hvcc/hvfctl-f77_si19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si21-hvcc: golden/hvcc/hvfctl-f77_si21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si22-hvcc: golden/hvcc/hvfctl-f77_si22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si23-hvcc: golden/hvcc/hvfctl-f77_si23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si24-hvcc: golden/hvcc/hvfctl-f77_si24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si25-hvcc: golden/hvcc/hvfctl-f77_si25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si26-hvcc: golden/hvcc/hvfctl-f77_si26.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_si27-hvcc: golden/hvcc/hvfctl-f77_si27.out
	exact $@ $^
	trace $@ $^

# Control `cos` (batch 8's forms, f77_co*).
hvfctl-f77_co01-hvcc: golden/hvcc/hvfctl-f77_co01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co06-hvcc: golden/hvcc/hvfctl-f77_co06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co07-hvcc: golden/hvcc/hvfctl-f77_co07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co08-hvcc: golden/hvcc/hvfctl-f77_co08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co09-hvcc: golden/hvcc/hvfctl-f77_co09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co10-hvcc: golden/hvcc/hvfctl-f77_co10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co11-hvcc: golden/hvcc/hvfctl-f77_co11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co12-hvcc: golden/hvcc/hvfctl-f77_co12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co13-hvcc: golden/hvcc/hvfctl-f77_co13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co14-hvcc: golden/hvcc/hvfctl-f77_co14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co15-hvcc: golden/hvcc/hvfctl-f77_co15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co19-hvcc: golden/hvcc/hvfctl-f77_co19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co21-hvcc: golden/hvcc/hvfctl-f77_co21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co22-hvcc: golden/hvcc/hvfctl-f77_co22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co23-hvcc: golden/hvcc/hvfctl-f77_co23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co24-hvcc: golden/hvcc/hvfctl-f77_co24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co25-hvcc: golden/hvcc/hvfctl-f77_co25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_co26-hvcc: golden/hvcc/hvfctl-f77_co26.out
	exact $@ $^
	trace $@ $^

# Control `tan` (batch 8's forms, f77_ta*).
hvfctl-f77_ta01-hvcc: golden/hvcc/hvfctl-f77_ta01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta06-hvcc: golden/hvcc/hvfctl-f77_ta06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta07-hvcc: golden/hvcc/hvfctl-f77_ta07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta08-hvcc: golden/hvcc/hvfctl-f77_ta08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta09-hvcc: golden/hvcc/hvfctl-f77_ta09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta10-hvcc: golden/hvcc/hvfctl-f77_ta10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta11-hvcc: golden/hvcc/hvfctl-f77_ta11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta12-hvcc: golden/hvcc/hvfctl-f77_ta12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta13-hvcc: golden/hvcc/hvfctl-f77_ta13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta14-hvcc: golden/hvcc/hvfctl-f77_ta14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta15-hvcc: golden/hvcc/hvfctl-f77_ta15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta19-hvcc: golden/hvcc/hvfctl-f77_ta19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta21-hvcc: golden/hvcc/hvfctl-f77_ta21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta22-hvcc: golden/hvcc/hvfctl-f77_ta22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta23-hvcc: golden/hvcc/hvfctl-f77_ta23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta24-hvcc: golden/hvcc/hvfctl-f77_ta24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta25-hvcc: golden/hvcc/hvfctl-f77_ta25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_ta26-hvcc: golden/hvcc/hvfctl-f77_ta26.out
	exact $@ $^
	trace $@ $^

# Control `atan` (batch 8's forms, f77_an*).
hvfctl-f77_an01-hvcc: golden/hvcc/hvfctl-f77_an01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an06-hvcc: golden/hvcc/hvfctl-f77_an06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an07-hvcc: golden/hvcc/hvfctl-f77_an07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an08-hvcc: golden/hvcc/hvfctl-f77_an08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an09-hvcc: golden/hvcc/hvfctl-f77_an09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an10-hvcc: golden/hvcc/hvfctl-f77_an10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an11-hvcc: golden/hvcc/hvfctl-f77_an11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an12-hvcc: golden/hvcc/hvfctl-f77_an12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an13-hvcc: golden/hvcc/hvfctl-f77_an13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an14-hvcc: golden/hvcc/hvfctl-f77_an14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an15-hvcc: golden/hvcc/hvfctl-f77_an15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an16-hvcc: golden/hvcc/hvfctl-f77_an16.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an17-hvcc: golden/hvcc/hvfctl-f77_an17.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an19-hvcc: golden/hvcc/hvfctl-f77_an19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an21-hvcc: golden/hvcc/hvfctl-f77_an21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an22-hvcc: golden/hvcc/hvfctl-f77_an22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an23-hvcc: golden/hvcc/hvfctl-f77_an23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an24-hvcc: golden/hvcc/hvfctl-f77_an24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an25-hvcc: golden/hvcc/hvfctl-f77_an25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_an26-hvcc: golden/hvcc/hvfctl-f77_an26.out
	exact $@ $^
	trace $@ $^

# Control `wrap` (batch 8's forms, f77_wr*).
hvfctl-f77_wr01-hvcc: golden/hvcc/hvfctl-f77_wr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr06-hvcc: golden/hvcc/hvfctl-f77_wr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr07-hvcc: golden/hvcc/hvfctl-f77_wr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr08-hvcc: golden/hvcc/hvfctl-f77_wr08.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr09-hvcc: golden/hvcc/hvfctl-f77_wr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr10-hvcc: golden/hvcc/hvfctl-f77_wr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr11-hvcc: golden/hvcc/hvfctl-f77_wr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr12-hvcc: golden/hvcc/hvfctl-f77_wr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr13-hvcc: golden/hvcc/hvfctl-f77_wr13.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr14-hvcc: golden/hvcc/hvfctl-f77_wr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr15-hvcc: golden/hvcc/hvfctl-f77_wr15.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr19-hvcc: golden/hvcc/hvfctl-f77_wr19.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr21-hvcc: golden/hvcc/hvfctl-f77_wr21.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr22-hvcc: golden/hvcc/hvfctl-f77_wr22.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr23-hvcc: golden/hvcc/hvfctl-f77_wr23.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr24-hvcc: golden/hvcc/hvfctl-f77_wr24.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr25-hvcc: golden/hvcc/hvfctl-f77_wr25.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr26-hvcc: golden/hvcc/hvfctl-f77_wr26.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr27-hvcc: golden/hvcc/hvfctl-f77_wr27.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr28-hvcc: golden/hvcc/hvfctl-f77_wr28.out
	exact $@ $^
	trace $@ $^

hvfctl-f77_wr29-hvcc: golden/hvcc/hvfctl-f77_wr29.out
	exact $@ $^
	trace $@ $^

# Control `ftom` (batch 9's forms, f78_ft*).
hvfctl-f78_ft01-hvcc: golden/hvcc/hvfctl-f78_ft01.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft06-hvcc: golden/hvcc/hvfctl-f78_ft06.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft07-hvcc: golden/hvcc/hvfctl-f78_ft07.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft08-hvcc: golden/hvcc/hvfctl-f78_ft08.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft09-hvcc: golden/hvcc/hvfctl-f78_ft09.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft10-hvcc: golden/hvcc/hvfctl-f78_ft10.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft11-hvcc: golden/hvcc/hvfctl-f78_ft11.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft12-hvcc: golden/hvcc/hvfctl-f78_ft12.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft13-hvcc: golden/hvcc/hvfctl-f78_ft13.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft14-hvcc: golden/hvcc/hvfctl-f78_ft14.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft15-hvcc: golden/hvcc/hvfctl-f78_ft15.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft16-hvcc: golden/hvcc/hvfctl-f78_ft16.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft17-hvcc: golden/hvcc/hvfctl-f78_ft17.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft19-hvcc: golden/hvcc/hvfctl-f78_ft19.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft21-hvcc: golden/hvcc/hvfctl-f78_ft21.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft22-hvcc: golden/hvcc/hvfctl-f78_ft22.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft23-hvcc: golden/hvcc/hvfctl-f78_ft23.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft24-hvcc: golden/hvcc/hvfctl-f78_ft24.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft25-hvcc: golden/hvcc/hvfctl-f78_ft25.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft26-hvcc: golden/hvcc/hvfctl-f78_ft26.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft27-hvcc: golden/hvcc/hvfctl-f78_ft27.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft28-hvcc: golden/hvcc/hvfctl-f78_ft28.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_ft29-hvcc: golden/hvcc/hvfctl-f78_ft29.out
	exact $@ $^
	trace $@ $^

# Control `dbtopow` (batch 9's forms, f78_dp*).
hvfctl-f78_dp01-hvcc: golden/hvcc/hvfctl-f78_dp01.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp06-hvcc: golden/hvcc/hvfctl-f78_dp06.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp07-hvcc: golden/hvcc/hvfctl-f78_dp07.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp08-hvcc: golden/hvcc/hvfctl-f78_dp08.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp09-hvcc: golden/hvcc/hvfctl-f78_dp09.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp10-hvcc: golden/hvcc/hvfctl-f78_dp10.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp11-hvcc: golden/hvcc/hvfctl-f78_dp11.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp12-hvcc: golden/hvcc/hvfctl-f78_dp12.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp13-hvcc: golden/hvcc/hvfctl-f78_dp13.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp14-hvcc: golden/hvcc/hvfctl-f78_dp14.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp15-hvcc: golden/hvcc/hvfctl-f78_dp15.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp16-hvcc: golden/hvcc/hvfctl-f78_dp16.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp17-hvcc: golden/hvcc/hvfctl-f78_dp17.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp19-hvcc: golden/hvcc/hvfctl-f78_dp19.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp21-hvcc: golden/hvcc/hvfctl-f78_dp21.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp22-hvcc: golden/hvcc/hvfctl-f78_dp22.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp23-hvcc: golden/hvcc/hvfctl-f78_dp23.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp24-hvcc: golden/hvcc/hvfctl-f78_dp24.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp25-hvcc: golden/hvcc/hvfctl-f78_dp25.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp26-hvcc: golden/hvcc/hvfctl-f78_dp26.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp27-hvcc: golden/hvcc/hvfctl-f78_dp27.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp28-hvcc: golden/hvcc/hvfctl-f78_dp28.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp29-hvcc: golden/hvcc/hvfctl-f78_dp29.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dp30-hvcc: golden/hvcc/hvfctl-f78_dp30.out
	exact $@ $^
	trace $@ $^

# Control `dbtorms` (batch 9's forms, f78_dr*).
hvfctl-f78_dr01-hvcc: golden/hvcc/hvfctl-f78_dr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr06-hvcc: golden/hvcc/hvfctl-f78_dr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr07-hvcc: golden/hvcc/hvfctl-f78_dr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr08-hvcc: golden/hvcc/hvfctl-f78_dr08.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr09-hvcc: golden/hvcc/hvfctl-f78_dr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr10-hvcc: golden/hvcc/hvfctl-f78_dr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr11-hvcc: golden/hvcc/hvfctl-f78_dr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr12-hvcc: golden/hvcc/hvfctl-f78_dr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr13-hvcc: golden/hvcc/hvfctl-f78_dr13.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr14-hvcc: golden/hvcc/hvfctl-f78_dr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr15-hvcc: golden/hvcc/hvfctl-f78_dr15.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr16-hvcc: golden/hvcc/hvfctl-f78_dr16.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr17-hvcc: golden/hvcc/hvfctl-f78_dr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr19-hvcc: golden/hvcc/hvfctl-f78_dr19.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr21-hvcc: golden/hvcc/hvfctl-f78_dr21.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr22-hvcc: golden/hvcc/hvfctl-f78_dr22.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr23-hvcc: golden/hvcc/hvfctl-f78_dr23.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr24-hvcc: golden/hvcc/hvfctl-f78_dr24.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr25-hvcc: golden/hvcc/hvfctl-f78_dr25.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr26-hvcc: golden/hvcc/hvfctl-f78_dr26.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr27-hvcc: golden/hvcc/hvfctl-f78_dr27.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr28-hvcc: golden/hvcc/hvfctl-f78_dr28.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_dr29-hvcc: golden/hvcc/hvfctl-f78_dr29.out
	exact $@ $^
	trace $@ $^

# Control `powtodb` (batch 9's forms, f78_pw*).
hvfctl-f78_pw01-hvcc: golden/hvcc/hvfctl-f78_pw01.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw06-hvcc: golden/hvcc/hvfctl-f78_pw06.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw07-hvcc: golden/hvcc/hvfctl-f78_pw07.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw08-hvcc: golden/hvcc/hvfctl-f78_pw08.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw09-hvcc: golden/hvcc/hvfctl-f78_pw09.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw10-hvcc: golden/hvcc/hvfctl-f78_pw10.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw11-hvcc: golden/hvcc/hvfctl-f78_pw11.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw12-hvcc: golden/hvcc/hvfctl-f78_pw12.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw13-hvcc: golden/hvcc/hvfctl-f78_pw13.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw14-hvcc: golden/hvcc/hvfctl-f78_pw14.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw15-hvcc: golden/hvcc/hvfctl-f78_pw15.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw16-hvcc: golden/hvcc/hvfctl-f78_pw16.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw17-hvcc: golden/hvcc/hvfctl-f78_pw17.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw19-hvcc: golden/hvcc/hvfctl-f78_pw19.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw21-hvcc: golden/hvcc/hvfctl-f78_pw21.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw22-hvcc: golden/hvcc/hvfctl-f78_pw22.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw23-hvcc: golden/hvcc/hvfctl-f78_pw23.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw24-hvcc: golden/hvcc/hvfctl-f78_pw24.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw25-hvcc: golden/hvcc/hvfctl-f78_pw25.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw26-hvcc: golden/hvcc/hvfctl-f78_pw26.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw27-hvcc: golden/hvcc/hvfctl-f78_pw27.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw28-hvcc: golden/hvcc/hvfctl-f78_pw28.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw29-hvcc: golden/hvcc/hvfctl-f78_pw29.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_pw30-hvcc: golden/hvcc/hvfctl-f78_pw30.out
	exact $@ $^
	trace $@ $^

# Control `rmstodb` (batch 9's forms, f78_rm*).
hvfctl-f78_rm01-hvcc: golden/hvcc/hvfctl-f78_rm01.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm06-hvcc: golden/hvcc/hvfctl-f78_rm06.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm07-hvcc: golden/hvcc/hvfctl-f78_rm07.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm08-hvcc: golden/hvcc/hvfctl-f78_rm08.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm09-hvcc: golden/hvcc/hvfctl-f78_rm09.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm10-hvcc: golden/hvcc/hvfctl-f78_rm10.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm11-hvcc: golden/hvcc/hvfctl-f78_rm11.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm12-hvcc: golden/hvcc/hvfctl-f78_rm12.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm13-hvcc: golden/hvcc/hvfctl-f78_rm13.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm14-hvcc: golden/hvcc/hvfctl-f78_rm14.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm15-hvcc: golden/hvcc/hvfctl-f78_rm15.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm16-hvcc: golden/hvcc/hvfctl-f78_rm16.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm17-hvcc: golden/hvcc/hvfctl-f78_rm17.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm19-hvcc: golden/hvcc/hvfctl-f78_rm19.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm21-hvcc: golden/hvcc/hvfctl-f78_rm21.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm22-hvcc: golden/hvcc/hvfctl-f78_rm22.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm23-hvcc: golden/hvcc/hvfctl-f78_rm23.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm24-hvcc: golden/hvcc/hvfctl-f78_rm24.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm25-hvcc: golden/hvcc/hvfctl-f78_rm25.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm26-hvcc: golden/hvcc/hvfctl-f78_rm26.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm27-hvcc: golden/hvcc/hvfctl-f78_rm27.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_rm28-hvcc: golden/hvcc/hvfctl-f78_rm28.out
	exact $@ $^
	trace $@ $^

# `makenote` (batch 9's forms, f78_mk*).
hvfctl-f78_mk01-hvcc: golden/hvcc/hvfctl-f78_mk01.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk02-hvcc: golden/hvcc/hvfctl-f78_mk02.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk03-hvcc: golden/hvcc/hvfctl-f78_mk03.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk07-hvcc: golden/hvcc/hvfctl-f78_mk07.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk08-hvcc: golden/hvcc/hvfctl-f78_mk08.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk09-hvcc: golden/hvcc/hvfctl-f78_mk09.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk10-hvcc: golden/hvcc/hvfctl-f78_mk10.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk11-hvcc: golden/hvcc/hvfctl-f78_mk11.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk12-hvcc: golden/hvcc/hvfctl-f78_mk12.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk13-hvcc: golden/hvcc/hvfctl-f78_mk13.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk14-hvcc: golden/hvcc/hvfctl-f78_mk14.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk15-hvcc: golden/hvcc/hvfctl-f78_mk15.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk16-hvcc: golden/hvcc/hvfctl-f78_mk16.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk17-hvcc: golden/hvcc/hvfctl-f78_mk17.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk18-hvcc: golden/hvcc/hvfctl-f78_mk18.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk20-hvcc: golden/hvcc/hvfctl-f78_mk20.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk21-hvcc: golden/hvcc/hvfctl-f78_mk21.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk22-hvcc: golden/hvcc/hvfctl-f78_mk22.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk23-hvcc: golden/hvcc/hvfctl-f78_mk23.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk25-hvcc: golden/hvcc/hvfctl-f78_mk25.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk26-hvcc: golden/hvcc/hvfctl-f78_mk26.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk27-hvcc: golden/hvcc/hvfctl-f78_mk27.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk28-hvcc: golden/hvcc/hvfctl-f78_mk28.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk29-hvcc: golden/hvcc/hvfctl-f78_mk29.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk31-hvcc: golden/hvcc/hvfctl-f78_mk31.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk32-hvcc: golden/hvcc/hvfctl-f78_mk32.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_mk34-hvcc: golden/hvcc/hvfctl-f78_mk34.out
	exact $@ $^
	trace $@ $^

# `stripnote` (batch 9's forms, f78_sn*).
hvfctl-f78_sn01-hvcc: golden/hvcc/hvfctl-f78_sn01.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn02-hvcc: golden/hvcc/hvfctl-f78_sn02.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn03-hvcc: golden/hvcc/hvfctl-f78_sn03.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn04-hvcc: golden/hvcc/hvfctl-f78_sn04.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn05-hvcc: golden/hvcc/hvfctl-f78_sn05.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn06-hvcc: golden/hvcc/hvfctl-f78_sn06.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn07-hvcc: golden/hvcc/hvfctl-f78_sn07.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn08-hvcc: golden/hvcc/hvfctl-f78_sn08.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn09-hvcc: golden/hvcc/hvfctl-f78_sn09.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn10-hvcc: golden/hvcc/hvfctl-f78_sn10.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn11-hvcc: golden/hvcc/hvfctl-f78_sn11.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn14-hvcc: golden/hvcc/hvfctl-f78_sn14.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn15-hvcc: golden/hvcc/hvfctl-f78_sn15.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn17-hvcc: golden/hvcc/hvfctl-f78_sn17.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn18-hvcc: golden/hvcc/hvfctl-f78_sn18.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn19-hvcc: golden/hvcc/hvfctl-f78_sn19.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn20-hvcc: golden/hvcc/hvfctl-f78_sn20.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn21-hvcc: golden/hvcc/hvfctl-f78_sn21.out
	exact $@ $^
	trace $@ $^

hvfctl-f78_sn22-hvcc: golden/hvcc/hvfctl-f78_sn22.out
	exact $@ $^
	trace $@ $^

# Control binops of batches 5-7 (`+ - * / div mod %`, comparisons, bitwise / logical, atan2) in the forms the earlier lowering refused (bf81's list).
hvfctl-f74_pl12-hvcc: golden/hvcc/hvfctl-f74_pl12.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pl13-hvcc: golden/hvcc/hvfctl-f74_pl13.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi12-hvcc: golden/hvcc/hvfctl-f74_mi12.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mi13-hvcc: golden/hvcc/hvfctl-f74_mi13.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti12-hvcc: golden/hvcc/hvfctl-f74_ti12.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ti13-hvcc: golden/hvcc/hvfctl-f74_ti13.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov12-hvcc: golden/hvcc/hvfctl-f74_ov12.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_ov13-hvcc: golden/hvcc/hvfctl-f74_ov13.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_dv13-hvcc: golden/hvcc/hvfctl-f74_dv13.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo12-hvcc: golden/hvcc/hvfctl-f74_mo12.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_mo13-hvcc: golden/hvcc/hvfctl-f74_mo13.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc12-hvcc: golden/hvcc/hvfctl-f74_pc12.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pc13-hvcc: golden/hvcc/hvfctl-f74_pc13.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw12-hvcc: golden/hvcc/hvfctl-f74_pw12.out
	exact $@ $^
	trace $@ $^

hvfctl-f74_pw13-hvcc: golden/hvcc/hvfctl-f74_pw13.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt12-hvcc: golden/hvcc/hvfctl-f75_gt12.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt13-hvcc: golden/hvcc/hvfctl-f75_gt13.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_gt29-hvcc: golden/hvcc/hvfctl-f75_gt29.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt12-hvcc: golden/hvcc/hvfctl-f75_lt12.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt13-hvcc: golden/hvcc/hvfctl-f75_lt13.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_lt29-hvcc: golden/hvcc/hvfctl-f75_lt29.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge12-hvcc: golden/hvcc/hvfctl-f75_ge12.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge13-hvcc: golden/hvcc/hvfctl-f75_ge13.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ge29-hvcc: golden/hvcc/hvfctl-f75_ge29.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le12-hvcc: golden/hvcc/hvfctl-f75_le12.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le13-hvcc: golden/hvcc/hvfctl-f75_le13.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_le29-hvcc: golden/hvcc/hvfctl-f75_le29.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq12-hvcc: golden/hvcc/hvfctl-f75_eq12.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq13-hvcc: golden/hvcc/hvfctl-f75_eq13.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_eq29-hvcc: golden/hvcc/hvfctl-f75_eq29.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne12-hvcc: golden/hvcc/hvfctl-f75_ne12.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne13-hvcc: golden/hvcc/hvfctl-f75_ne13.out
	exact $@ $^
	trace $@ $^

hvfctl-f75_ne29-hvcc: golden/hvcc/hvfctl-f75_ne29.out
	exact $@ $^
	trace $@ $^

hvfctl-herr40_e02_binop_symarg-hvcc: golden/hvcc/hvfctl-herr40_e02_binop_symarg.out
	exact $@ $^
	trace $@ $^

hvfctl-herr40_e03_binop_two_args-hvcc: golden/hvcc/hvfctl-herr40_e03_binop_two_args.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba12-hvcc: golden/hvcc/hvfctl-f76_ba12.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_ba13-hvcc: golden/hvcc/hvfctl-f76_ba13.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo12-hvcc: golden/hvcc/hvfctl-f76_bo12.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_bo13-hvcc: golden/hvcc/hvfctl-f76_bo13.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la12-hvcc: golden/hvcc/hvfctl-f76_la12.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la13-hvcc: golden/hvcc/hvfctl-f76_la13.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_la29-hvcc: golden/hvcc/hvfctl-f76_la29.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo12-hvcc: golden/hvcc/hvfctl-f76_lo12.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo13-hvcc: golden/hvcc/hvfctl-f76_lo13.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_lo29-hvcc: golden/hvcc/hvfctl-f76_lo29.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl12-hvcc: golden/hvcc/hvfctl-f76_sl12.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sl13-hvcc: golden/hvcc/hvfctl-f76_sl13.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr12-hvcc: golden/hvcc/hvfctl-f76_sr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_sr13-hvcc: golden/hvcc/hvfctl-f76_sr13.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at02-hvcc: golden/hvcc/hvfctl-f76_at02.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at12-hvcc: golden/hvcc/hvfctl-f76_at12.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at13-hvcc: golden/hvcc/hvfctl-f76_at13.out
	exact $@ $^
	trace $@ $^

hvfctl-f76_at14-hvcc: golden/hvcc/hvfctl-f76_at14.out
	exact $@ $^
	trace $@ $^

hvfctl-ctl42_e03_atan2_creation_arg-hvcc: golden/hvcc/hvfctl-ctl42_e03_atan2_creation_arg.out
	exact $@ $^
	trace $@ $^

# `snapshot~`, `env~`, `threshold~`, `tabread`, `tabwrite`, `table` (batch 14's forms).
hvfctl-f83_sn01-hvcc: golden/hvcc/hvfctl-f83_sn01.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn02-hvcc: golden/hvcc/hvfctl-f83_sn02.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn03-hvcc: golden/hvcc/hvfctl-f83_sn03.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn04-hvcc: golden/hvcc/hvfctl-f83_sn04.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn05-hvcc: golden/hvcc/hvfctl-f83_sn05.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn06-hvcc: golden/hvcc/hvfctl-f83_sn06.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn07-hvcc: golden/hvcc/hvfctl-f83_sn07.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn08-hvcc: golden/hvcc/hvfctl-f83_sn08.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn10-hvcc: golden/hvcc/hvfctl-f83_sn10.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn11-hvcc: golden/hvcc/hvfctl-f83_sn11.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn12-hvcc: golden/hvcc/hvfctl-f83_sn12.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn14-hvcc: golden/hvcc/hvfctl-f83_sn14.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn15-hvcc: golden/hvcc/hvfctl-f83_sn15.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn18-hvcc: golden/hvcc/hvfctl-f83_sn18.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_sn20-hvcc: golden/hvcc/hvfctl-f83_sn20.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev01-hvcc: golden/hvcc/hvfctl-f83_ev01.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev02-hvcc: golden/hvcc/hvfctl-f83_ev02.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev03-hvcc: golden/hvcc/hvfctl-f83_ev03.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev04-hvcc: golden/hvcc/hvfctl-f83_ev04.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev05-hvcc: golden/hvcc/hvfctl-f83_ev05.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev06-hvcc: golden/hvcc/hvfctl-f83_ev06.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev07-hvcc: golden/hvcc/hvfctl-f83_ev07.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev08-hvcc: golden/hvcc/hvfctl-f83_ev08.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev09-hvcc: golden/hvcc/hvfctl-f83_ev09.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev10-hvcc: golden/hvcc/hvfctl-f83_ev10.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev11-hvcc: golden/hvcc/hvfctl-f83_ev11.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev13-hvcc: golden/hvcc/hvfctl-f83_ev13.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev14-hvcc: golden/hvcc/hvfctl-f83_ev14.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev15-hvcc: golden/hvcc/hvfctl-f83_ev15.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev16-hvcc: golden/hvcc/hvfctl-f83_ev16.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev17-hvcc: golden/hvcc/hvfctl-f83_ev17.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev20-hvcc: golden/hvcc/hvfctl-f83_ev20.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev21-hvcc: golden/hvcc/hvfctl-f83_ev21.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev22-hvcc: golden/hvcc/hvfctl-f83_ev22.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th01-hvcc: golden/hvcc/hvfctl-f83_th01.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th02-hvcc: golden/hvcc/hvfctl-f83_th02.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th03-hvcc: golden/hvcc/hvfctl-f83_th03.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th04-hvcc: golden/hvcc/hvfctl-f83_th04.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th05-hvcc: golden/hvcc/hvfctl-f83_th05.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th07-hvcc: golden/hvcc/hvfctl-f83_th07.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th08-hvcc: golden/hvcc/hvfctl-f83_th08.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th09-hvcc: golden/hvcc/hvfctl-f83_th09.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th11-hvcc: golden/hvcc/hvfctl-f83_th11.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th12-hvcc: golden/hvcc/hvfctl-f83_th12.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th13-hvcc: golden/hvcc/hvfctl-f83_th13.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th14-hvcc: golden/hvcc/hvfctl-f83_th14.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th15-hvcc: golden/hvcc/hvfctl-f83_th15.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th16-hvcc: golden/hvcc/hvfctl-f83_th16.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th17-hvcc: golden/hvcc/hvfctl-f83_th17.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th18-hvcc: golden/hvcc/hvfctl-f83_th18.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th19-hvcc: golden/hvcc/hvfctl-f83_th19.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th20-hvcc: golden/hvcc/hvfctl-f83_th20.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th22-hvcc: golden/hvcc/hvfctl-f83_th22.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th25-hvcc: golden/hvcc/hvfctl-f83_th25.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_th26-hvcc: golden/hvcc/hvfctl-f83_th26.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr01-hvcc: golden/hvcc/hvfctl-f83_tr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr02-hvcc: golden/hvcc/hvfctl-f83_tr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr03-hvcc: golden/hvcc/hvfctl-f83_tr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr04-hvcc: golden/hvcc/hvfctl-f83_tr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr05-hvcc: golden/hvcc/hvfctl-f83_tr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr06-hvcc: golden/hvcc/hvfctl-f83_tr06.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr08-hvcc: golden/hvcc/hvfctl-f83_tr08.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr09-hvcc: golden/hvcc/hvfctl-f83_tr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr10-hvcc: golden/hvcc/hvfctl-f83_tr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr11-hvcc: golden/hvcc/hvfctl-f83_tr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr12-hvcc: golden/hvcc/hvfctl-f83_tr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr13-hvcc: golden/hvcc/hvfctl-f83_tr13.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr14-hvcc: golden/hvcc/hvfctl-f83_tr14.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr17-hvcc: golden/hvcc/hvfctl-f83_tr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr18-hvcc: golden/hvcc/hvfctl-f83_tr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr22-hvcc: golden/hvcc/hvfctl-f83_tr22.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr23-hvcc: golden/hvcc/hvfctl-f83_tr23.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr24-hvcc: golden/hvcc/hvfctl-f83_tr24.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tr25-hvcc: golden/hvcc/hvfctl-f83_tr25.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw01-hvcc: golden/hvcc/hvfctl-f83_tw01.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw02-hvcc: golden/hvcc/hvfctl-f83_tw02.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw03-hvcc: golden/hvcc/hvfctl-f83_tw03.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw04-hvcc: golden/hvcc/hvfctl-f83_tw04.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw05-hvcc: golden/hvcc/hvfctl-f83_tw05.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw08-hvcc: golden/hvcc/hvfctl-f83_tw08.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw09-hvcc: golden/hvcc/hvfctl-f83_tw09.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw10-hvcc: golden/hvcc/hvfctl-f83_tw10.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw11-hvcc: golden/hvcc/hvfctl-f83_tw11.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw12-hvcc: golden/hvcc/hvfctl-f83_tw12.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw15-hvcc: golden/hvcc/hvfctl-f83_tw15.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw16-hvcc: golden/hvcc/hvfctl-f83_tw16.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw17-hvcc: golden/hvcc/hvfctl-f83_tw17.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw18-hvcc: golden/hvcc/hvfctl-f83_tw18.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw19-hvcc: golden/hvcc/hvfctl-f83_tw19.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw22-hvcc: golden/hvcc/hvfctl-f83_tw22.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw23-hvcc: golden/hvcc/hvfctl-f83_tw23.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tw24-hvcc: golden/hvcc/hvfctl-f83_tw24.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tb01-hvcc: golden/hvcc/hvfctl-f83_tb01.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tb08-hvcc: golden/hvcc/hvfctl-f83_tb08.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tb11-hvcc: golden/hvcc/hvfctl-f83_tb11.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_tb12-hvcc: golden/hvcc/hvfctl-f83_tb12.out
	exact $@ $^
	trace $@ $^

# `tgl`, `bng`, `floatatom`, `symbolatom`, `nbx`, `hsl`, `vsl`, `loadbang`, `until` (batch 15's forms).
hvfctl-f84_tg01-hvcc: golden/hvcc/hvfctl-f84_tg01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg02-hvcc: golden/hvcc/hvfctl-f84_tg02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg03-hvcc: golden/hvcc/hvfctl-f84_tg03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg04-hvcc: golden/hvcc/hvfctl-f84_tg04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg05-hvcc: golden/hvcc/hvfctl-f84_tg05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg10-hvcc: golden/hvcc/hvfctl-f84_tg10.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg12-hvcc: golden/hvcc/hvfctl-f84_tg12.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg13-hvcc: golden/hvcc/hvfctl-f84_tg13.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg14-hvcc: golden/hvcc/hvfctl-f84_tg14.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg20-hvcc: golden/hvcc/hvfctl-f84_tg20.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg21-hvcc: golden/hvcc/hvfctl-f84_tg21.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_tg22-hvcc: golden/hvcc/hvfctl-f84_tg22.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn01-hvcc: golden/hvcc/hvfctl-f84_bn01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn02-hvcc: golden/hvcc/hvfctl-f84_bn02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn03-hvcc: golden/hvcc/hvfctl-f84_bn03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn04-hvcc: golden/hvcc/hvfctl-f84_bn04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn05-hvcc: golden/hvcc/hvfctl-f84_bn05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn06-hvcc: golden/hvcc/hvfctl-f84_bn06.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn07-hvcc: golden/hvcc/hvfctl-f84_bn07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn08-hvcc: golden/hvcc/hvfctl-f84_bn08.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn09-hvcc: golden/hvcc/hvfctl-f84_bn09.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn10-hvcc: golden/hvcc/hvfctl-f84_bn10.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn11-hvcc: golden/hvcc/hvfctl-f84_bn11.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_bn14-hvcc: golden/hvcc/hvfctl-f84_bn14.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa01-hvcc: golden/hvcc/hvfctl-f84_fa01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa02-hvcc: golden/hvcc/hvfctl-f84_fa02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa03-hvcc: golden/hvcc/hvfctl-f84_fa03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa05-hvcc: golden/hvcc/hvfctl-f84_fa05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa06-hvcc: golden/hvcc/hvfctl-f84_fa06.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa07-hvcc: golden/hvcc/hvfctl-f84_fa07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa08-hvcc: golden/hvcc/hvfctl-f84_fa08.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa09-hvcc: golden/hvcc/hvfctl-f84_fa09.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa11-hvcc: golden/hvcc/hvfctl-f84_fa11.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa12-hvcc: golden/hvcc/hvfctl-f84_fa12.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_fa15-hvcc: golden/hvcc/hvfctl-f84_fa15.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa01-hvcc: golden/hvcc/hvfctl-f84_sa01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa02-hvcc: golden/hvcc/hvfctl-f84_sa02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa03-hvcc: golden/hvcc/hvfctl-f84_sa03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa04-hvcc: golden/hvcc/hvfctl-f84_sa04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa05-hvcc: golden/hvcc/hvfctl-f84_sa05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa06-hvcc: golden/hvcc/hvfctl-f84_sa06.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa07-hvcc: golden/hvcc/hvfctl-f84_sa07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_sa08-hvcc: golden/hvcc/hvfctl-f84_sa08.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb01-hvcc: golden/hvcc/hvfctl-f84_nb01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb02-hvcc: golden/hvcc/hvfctl-f84_nb02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb03-hvcc: golden/hvcc/hvfctl-f84_nb03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb04-hvcc: golden/hvcc/hvfctl-f84_nb04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb05-hvcc: golden/hvcc/hvfctl-f84_nb05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb07-hvcc: golden/hvcc/hvfctl-f84_nb07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb09-hvcc: golden/hvcc/hvfctl-f84_nb09.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb10-hvcc: golden/hvcc/hvfctl-f84_nb10.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb11-hvcc: golden/hvcc/hvfctl-f84_nb11.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb12-hvcc: golden/hvcc/hvfctl-f84_nb12.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_nb16-hvcc: golden/hvcc/hvfctl-f84_nb16.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs01-hvcc: golden/hvcc/hvfctl-f84_hs01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs02-hvcc: golden/hvcc/hvfctl-f84_hs02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs03-hvcc: golden/hvcc/hvfctl-f84_hs03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs04-hvcc: golden/hvcc/hvfctl-f84_hs04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs05-hvcc: golden/hvcc/hvfctl-f84_hs05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs07-hvcc: golden/hvcc/hvfctl-f84_hs07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs09-hvcc: golden/hvcc/hvfctl-f84_hs09.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs10-hvcc: golden/hvcc/hvfctl-f84_hs10.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs11-hvcc: golden/hvcc/hvfctl-f84_hs11.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs12-hvcc: golden/hvcc/hvfctl-f84_hs12.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_hs16-hvcc: golden/hvcc/hvfctl-f84_hs16.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs01-hvcc: golden/hvcc/hvfctl-f84_vs01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs02-hvcc: golden/hvcc/hvfctl-f84_vs02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs03-hvcc: golden/hvcc/hvfctl-f84_vs03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs04-hvcc: golden/hvcc/hvfctl-f84_vs04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs05-hvcc: golden/hvcc/hvfctl-f84_vs05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs07-hvcc: golden/hvcc/hvfctl-f84_vs07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs09-hvcc: golden/hvcc/hvfctl-f84_vs09.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs10-hvcc: golden/hvcc/hvfctl-f84_vs10.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs11-hvcc: golden/hvcc/hvfctl-f84_vs11.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs12-hvcc: golden/hvcc/hvfctl-f84_vs12.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_vs16-hvcc: golden/hvcc/hvfctl-f84_vs16.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb01-hvcc: golden/hvcc/hvfctl-f84_lb01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb02-hvcc: golden/hvcc/hvfctl-f84_lb02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb03-hvcc: golden/hvcc/hvfctl-f84_lb03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb04-hvcc: golden/hvcc/hvfctl-f84_lb04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb05-hvcc: golden/hvcc/hvfctl-f84_lb05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb06-hvcc: golden/hvcc/hvfctl-f84_lb06.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb07-hvcc: golden/hvcc/hvfctl-f84_lb07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb08-hvcc: golden/hvcc/hvfctl-f84_lb08.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb09-hvcc: golden/hvcc/hvfctl-f84_lb09.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb11-hvcc: golden/hvcc/hvfctl-f84_lb11.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb12-hvcc: golden/hvcc/hvfctl-f84_lb12.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb13-hvcc: golden/hvcc/hvfctl-f84_lb13.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb14-hvcc: golden/hvcc/hvfctl-f84_lb14.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb15-hvcc: golden/hvcc/hvfctl-f84_lb15.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb16-hvcc: golden/hvcc/hvfctl-f84_lb16.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_lb17-hvcc: golden/hvcc/hvfctl-f84_lb17.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un01-hvcc: golden/hvcc/hvfctl-f84_un01.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un02-hvcc: golden/hvcc/hvfctl-f84_un02.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un03-hvcc: golden/hvcc/hvfctl-f84_un03.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un04-hvcc: golden/hvcc/hvfctl-f84_un04.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un05-hvcc: golden/hvcc/hvfctl-f84_un05.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un06-hvcc: golden/hvcc/hvfctl-f84_un06.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un07-hvcc: golden/hvcc/hvfctl-f84_un07.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un08-hvcc: golden/hvcc/hvfctl-f84_un08.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un09-hvcc: golden/hvcc/hvfctl-f84_un09.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un10-hvcc: golden/hvcc/hvfctl-f84_un10.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un11-hvcc: golden/hvcc/hvfctl-f84_un11.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un12-hvcc: golden/hvcc/hvfctl-f84_un12.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un13-hvcc: golden/hvcc/hvfctl-f84_un13.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un14-hvcc: golden/hvcc/hvfctl-f84_un14.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un16-hvcc: golden/hvcc/hvfctl-f84_un16.out
	exact $@ $^
	trace $@ $^

hvfctl-f84_un17-hvcc: golden/hvcc/hvfctl-f84_un17.out
	exact $@ $^
	trace $@ $^

# `threshold~` and `env~` timing: the last sample of a block, later blocks (b92's list).
hvfctl-f83_th06-hvcc: golden/hvcc/hvfctl-f83_th06.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev18-hvcc: golden/hvcc/hvfctl-f83_ev18.out
	exact $@ $^
	trace $@ $^

hvfctl-f83_ev19-hvcc: golden/hvcc/hvfctl-f83_ev19.out
	exact $@ $^
	trace $@ $^

hvfctl-c83_thr_last_sample-hvcc: golden/hvcc/hvfctl-c83_thr_last_sample.out
	exact $@ $^
	trace $@ $^

hvfctl-t84_thr_s0-hvcc: golden/hvcc/hvfctl-t84_thr_s0.out
	exact $@ $^
	trace $@ $^

hvfctl-t84_thr_blk2-hvcc: golden/hvcc/hvfctl-t84_thr_blk2.out
	exact $@ $^
	trace $@ $^

hvfctl-t84_thr_rest-hvcc: golden/hvcc/hvfctl-t84_thr_rest.out
	exact $@ $^
	trace $@ $^

hvfctl-e84_env_float_sig-hvcc: golden/hvcc/hvfctl-e84_env_float_sig.out
	exact $@ $^
	trace $@ $^

hvfctl-e84_env_noin-hvcc: golden/hvcc/hvfctl-e84_env_noin.out
	exact $@ $^
	trace $@ $^

# `list` (every subcommand), `hradio`, `vradio`, `knob`, `cnv` (batch 16's forms).
hvfctl-f85_la01-hvcc: golden/hvcc/hvfctl-f85_la01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la02-hvcc: golden/hvcc/hvfctl-f85_la02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la03-hvcc: golden/hvcc/hvfctl-f85_la03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la04-hvcc: golden/hvcc/hvfctl-f85_la04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la05-hvcc: golden/hvcc/hvfctl-f85_la05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la06-hvcc: golden/hvcc/hvfctl-f85_la06.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la07-hvcc: golden/hvcc/hvfctl-f85_la07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la08-hvcc: golden/hvcc/hvfctl-f85_la08.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la09-hvcc: golden/hvcc/hvfctl-f85_la09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la10-hvcc: golden/hvcc/hvfctl-f85_la10.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la11-hvcc: golden/hvcc/hvfctl-f85_la11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la12-hvcc: golden/hvcc/hvfctl-f85_la12.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la13-hvcc: golden/hvcc/hvfctl-f85_la13.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la15-hvcc: golden/hvcc/hvfctl-f85_la15.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la16-hvcc: golden/hvcc/hvfctl-f85_la16.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la17-hvcc: golden/hvcc/hvfctl-f85_la17.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la18-hvcc: golden/hvcc/hvfctl-f85_la18.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la19-hvcc: golden/hvcc/hvfctl-f85_la19.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la20-hvcc: golden/hvcc/hvfctl-f85_la20.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la21-hvcc: golden/hvcc/hvfctl-f85_la21.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_la22-hvcc: golden/hvcc/hvfctl-f85_la22.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp01-hvcc: golden/hvcc/hvfctl-f85_lp01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp02-hvcc: golden/hvcc/hvfctl-f85_lp02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp03-hvcc: golden/hvcc/hvfctl-f85_lp03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp04-hvcc: golden/hvcc/hvfctl-f85_lp04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp05-hvcc: golden/hvcc/hvfctl-f85_lp05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp06-hvcc: golden/hvcc/hvfctl-f85_lp06.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp07-hvcc: golden/hvcc/hvfctl-f85_lp07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp08-hvcc: golden/hvcc/hvfctl-f85_lp08.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp09-hvcc: golden/hvcc/hvfctl-f85_lp09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp11-hvcc: golden/hvcc/hvfctl-f85_lp11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lp12-hvcc: golden/hvcc/hvfctl-f85_lp12.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls01-hvcc: golden/hvcc/hvfctl-f85_ls01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls02-hvcc: golden/hvcc/hvfctl-f85_ls02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls03-hvcc: golden/hvcc/hvfctl-f85_ls03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls04-hvcc: golden/hvcc/hvfctl-f85_ls04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls05-hvcc: golden/hvcc/hvfctl-f85_ls05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls06-hvcc: golden/hvcc/hvfctl-f85_ls06.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls07-hvcc: golden/hvcc/hvfctl-f85_ls07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls09-hvcc: golden/hvcc/hvfctl-f85_ls09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls10-hvcc: golden/hvcc/hvfctl-f85_ls10.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls11-hvcc: golden/hvcc/hvfctl-f85_ls11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls12-hvcc: golden/hvcc/hvfctl-f85_ls12.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls13-hvcc: golden/hvcc/hvfctl-f85_ls13.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls14-hvcc: golden/hvcc/hvfctl-f85_ls14.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls15-hvcc: golden/hvcc/hvfctl-f85_ls15.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls17-hvcc: golden/hvcc/hvfctl-f85_ls17.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls18-hvcc: golden/hvcc/hvfctl-f85_ls18.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls19-hvcc: golden/hvcc/hvfctl-f85_ls19.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ls20-hvcc: golden/hvcc/hvfctl-f85_ls20.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt01-hvcc: golden/hvcc/hvfctl-f85_lt01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt02-hvcc: golden/hvcc/hvfctl-f85_lt02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt03-hvcc: golden/hvcc/hvfctl-f85_lt03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt04-hvcc: golden/hvcc/hvfctl-f85_lt04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt05-hvcc: golden/hvcc/hvfctl-f85_lt05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt06-hvcc: golden/hvcc/hvfctl-f85_lt06.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt07-hvcc: golden/hvcc/hvfctl-f85_lt07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt08-hvcc: golden/hvcc/hvfctl-f85_lt08.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt09-hvcc: golden/hvcc/hvfctl-f85_lt09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt10-hvcc: golden/hvcc/hvfctl-f85_lt10.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_lt11-hvcc: golden/hvcc/hvfctl-f85_lt11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln01-hvcc: golden/hvcc/hvfctl-f85_ln01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln02-hvcc: golden/hvcc/hvfctl-f85_ln02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln03-hvcc: golden/hvcc/hvfctl-f85_ln03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln04-hvcc: golden/hvcc/hvfctl-f85_ln04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln05-hvcc: golden/hvcc/hvfctl-f85_ln05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln06-hvcc: golden/hvcc/hvfctl-f85_ln06.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln07-hvcc: golden/hvcc/hvfctl-f85_ln07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln08-hvcc: golden/hvcc/hvfctl-f85_ln08.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln09-hvcc: golden/hvcc/hvfctl-f85_ln09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln10-hvcc: golden/hvcc/hvfctl-f85_ln10.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_ln11-hvcc: golden/hvcc/hvfctl-f85_ln11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st01-hvcc: golden/hvcc/hvfctl-f85_st01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st02-hvcc: golden/hvcc/hvfctl-f85_st02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st03-hvcc: golden/hvcc/hvfctl-f85_st03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st04-hvcc: golden/hvcc/hvfctl-f85_st04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st05-hvcc: golden/hvcc/hvfctl-f85_st05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st06-hvcc: golden/hvcc/hvfctl-f85_st06.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st07-hvcc: golden/hvcc/hvfctl-f85_st07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st08-hvcc: golden/hvcc/hvfctl-f85_st08.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st09-hvcc: golden/hvcc/hvfctl-f85_st09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st11-hvcc: golden/hvcc/hvfctl-f85_st11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st12-hvcc: golden/hvcc/hvfctl-f85_st12.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st13-hvcc: golden/hvcc/hvfctl-f85_st13.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st14-hvcc: golden/hvcc/hvfctl-f85_st14.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st15-hvcc: golden/hvcc/hvfctl-f85_st15.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st16-hvcc: golden/hvcc/hvfctl-f85_st16.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st17-hvcc: golden/hvcc/hvfctl-f85_st17.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st18-hvcc: golden/hvcc/hvfctl-f85_st18.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st19-hvcc: golden/hvcc/hvfctl-f85_st19.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st20-hvcc: golden/hvcc/hvfctl-f85_st20.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st21-hvcc: golden/hvcc/hvfctl-f85_st21.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st22-hvcc: golden/hvcc/hvfctl-f85_st22.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st23-hvcc: golden/hvcc/hvfctl-f85_st23.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st24-hvcc: golden/hvcc/hvfctl-f85_st24.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st25-hvcc: golden/hvcc/hvfctl-f85_st25.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st26-hvcc: golden/hvcc/hvfctl-f85_st26.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st28-hvcc: golden/hvcc/hvfctl-f85_st28.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st29-hvcc: golden/hvcc/hvfctl-f85_st29.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st30-hvcc: golden/hvcc/hvfctl-f85_st30.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st31-hvcc: golden/hvcc/hvfctl-f85_st31.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st32-hvcc: golden/hvcc/hvfctl-f85_st32.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st34-hvcc: golden/hvcc/hvfctl-f85_st34.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st35-hvcc: golden/hvcc/hvfctl-f85_st35.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st36-hvcc: golden/hvcc/hvfctl-f85_st36.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st37-hvcc: golden/hvcc/hvfctl-f85_st37.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st38-hvcc: golden/hvcc/hvfctl-f85_st38.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st39-hvcc: golden/hvcc/hvfctl-f85_st39.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st41-hvcc: golden/hvcc/hvfctl-f85_st41.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st42-hvcc: golden/hvcc/hvfctl-f85_st42.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st43-hvcc: golden/hvcc/hvfctl-f85_st43.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st44-hvcc: golden/hvcc/hvfctl-f85_st44.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st45-hvcc: golden/hvcc/hvfctl-f85_st45.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_st46-hvcc: golden/hvcc/hvfctl-f85_st46.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr01-hvcc: golden/hvcc/hvfctl-f85_hr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr02-hvcc: golden/hvcc/hvfctl-f85_hr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr03-hvcc: golden/hvcc/hvfctl-f85_hr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr04-hvcc: golden/hvcc/hvfctl-f85_hr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr05-hvcc: golden/hvcc/hvfctl-f85_hr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr07-hvcc: golden/hvcc/hvfctl-f85_hr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr09-hvcc: golden/hvcc/hvfctl-f85_hr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr10-hvcc: golden/hvcc/hvfctl-f85_hr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr11-hvcc: golden/hvcc/hvfctl-f85_hr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr12-hvcc: golden/hvcc/hvfctl-f85_hr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr16-hvcc: golden/hvcc/hvfctl-f85_hr16.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr17-hvcc: golden/hvcc/hvfctl-f85_hr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_hr18-hvcc: golden/hvcc/hvfctl-f85_hr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr01-hvcc: golden/hvcc/hvfctl-f85_vr01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr02-hvcc: golden/hvcc/hvfctl-f85_vr02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr03-hvcc: golden/hvcc/hvfctl-f85_vr03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr04-hvcc: golden/hvcc/hvfctl-f85_vr04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr05-hvcc: golden/hvcc/hvfctl-f85_vr05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr07-hvcc: golden/hvcc/hvfctl-f85_vr07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr09-hvcc: golden/hvcc/hvfctl-f85_vr09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr10-hvcc: golden/hvcc/hvfctl-f85_vr10.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr11-hvcc: golden/hvcc/hvfctl-f85_vr11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr12-hvcc: golden/hvcc/hvfctl-f85_vr12.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr16-hvcc: golden/hvcc/hvfctl-f85_vr16.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr17-hvcc: golden/hvcc/hvfctl-f85_vr17.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_vr18-hvcc: golden/hvcc/hvfctl-f85_vr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn01-hvcc: golden/hvcc/hvfctl-f85_kn01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn02-hvcc: golden/hvcc/hvfctl-f85_kn02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn03-hvcc: golden/hvcc/hvfctl-f85_kn03.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn04-hvcc: golden/hvcc/hvfctl-f85_kn04.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn05-hvcc: golden/hvcc/hvfctl-f85_kn05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn07-hvcc: golden/hvcc/hvfctl-f85_kn07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn09-hvcc: golden/hvcc/hvfctl-f85_kn09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn10-hvcc: golden/hvcc/hvfctl-f85_kn10.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn11-hvcc: golden/hvcc/hvfctl-f85_kn11.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn12-hvcc: golden/hvcc/hvfctl-f85_kn12.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn16-hvcc: golden/hvcc/hvfctl-f85_kn16.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn19-hvcc: golden/hvcc/hvfctl-f85_kn19.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn20-hvcc: golden/hvcc/hvfctl-f85_kn20.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv01-hvcc: golden/hvcc/hvfctl-f85_cv01.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv02-hvcc: golden/hvcc/hvfctl-f85_cv02.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv05-hvcc: golden/hvcc/hvfctl-f85_cv05.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv06-hvcc: golden/hvcc/hvfctl-f85_cv06.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv07-hvcc: golden/hvcc/hvfctl-f85_cv07.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv08-hvcc: golden/hvcc/hvfctl-f85_cv08.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv09-hvcc: golden/hvcc/hvfctl-f85_cv09.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_cv10-hvcc: golden/hvcc/hvfctl-f85_cv10.out
	exact $@ $^
	trace $@ $^

# `[r __hv_init]`, loadbang priority (in sub-patches and abstractions) and `until` with a creation argument (b95's list).
hvfctl-p85_hv02-hvcc: golden/hvcc/hvfctl-p85_hv02.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv03-hvcc: golden/hvcc/hvfctl-p85_hv03.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv04-hvcc: golden/hvcc/hvfctl-p85_hv04.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv05-hvcc: golden/hvcc/hvfctl-p85_hv05.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv06-hvcc: golden/hvcc/hvfctl-p85_hv06.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv07-hvcc: golden/hvcc/hvfctl-p85_hv07.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv08-hvcc: golden/hvcc/hvfctl-p85_hv08.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv09-hvcc: golden/hvcc/hvfctl-p85_hv09.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv10-hvcc: golden/hvcc/hvfctl-p85_hv10.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv11-hvcc: golden/hvcc/hvfctl-p85_hv11.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv12-hvcc: golden/hvcc/hvfctl-p85_hv12.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv13-hvcc: golden/hvcc/hvfctl-p85_hv13.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv15-hvcc: golden/hvcc/hvfctl-p85_hv15.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv17-hvcc: golden/hvcc/hvfctl-p85_hv17.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_hv18-hvcc: golden/hvcc/hvfctl-p85_hv18.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb20-hvcc: golden/hvcc/hvfctl-p85_lb20.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb21-hvcc: golden/hvcc/hvfctl-p85_lb21.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb22-hvcc: golden/hvcc/hvfctl-p85_lb22.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb23-hvcc: golden/hvcc/hvfctl-p85_lb23.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb24-hvcc: golden/hvcc/hvfctl-p85_lb24.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb25-hvcc: golden/hvcc/hvfctl-p85_lb25.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb27-hvcc: golden/hvcc/hvfctl-p85_lb27.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb29-hvcc: golden/hvcc/hvfctl-p85_lb29.out
	exact $@ $^
	trace $@ $^

hvfctl-p85_lb30-hvcc: golden/hvcc/hvfctl-p85_lb30.out
	exact $@ $^
	trace $@ $^

hvfctl-c84_hvinit_alone-hvcc: golden/hvcc/hvfctl-c84_hvinit_alone.out
	exact $@ $^
	trace $@ $^

hvfctl-c84_hvinit_prio-hvcc: golden/hvcc/hvfctl-c84_hvinit_prio.out
	exact $@ $^
	trace $@ $^

hvfctl-e13_until_creation_arg-hvcc: golden/hvcc/hvfctl-e13_until_creation_arg.out
	exact $@ $^
	trace $@ $^

hvfctl-r49_01_loadbang_priority_arg-hvcc: golden/hvcc/hvfctl-r49_01_loadbang_priority_arg.out
	exact $@ $^
	trace $@ $^

# MIDI receivers (`notein` ... `midirealtimein`) sent to from inside the patch (batch 17's forms).
hvfctl-f86_ni27-hvcc: golden/hvcc/hvfctl-f86_ni27.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_ni28-hvcc: golden/hvcc/hvfctl-f86_ni28.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_ct32-hvcc: golden/hvcc/hvfctl-f86_ct32.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_ct33-hvcc: golden/hvcc/hvfctl-f86_ct33.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_bd27-hvcc: golden/hvcc/hvfctl-f86_bd27.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_bd28-hvcc: golden/hvcc/hvfctl-f86_bd28.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_pg27-hvcc: golden/hvcc/hvfctl-f86_pg27.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_pg28-hvcc: golden/hvcc/hvfctl-f86_pg28.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_tc27-hvcc: golden/hvcc/hvfctl-f86_tc27.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_tc28-hvcc: golden/hvcc/hvfctl-f86_tc28.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_pt27-hvcc: golden/hvcc/hvfctl-f86_pt27.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_pt28-hvcc: golden/hvcc/hvfctl-f86_pt28.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_mi18-hvcc: golden/hvcc/hvfctl-f86_mi18.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_mi19-hvcc: golden/hvcc/hvfctl-f86_mi19.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_mr18-hvcc: golden/hvcc/hvfctl-f86_mr18.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_mr19-hvcc: golden/hvcc/hvfctl-f86_mr19.out
	exact $@ $^
	trace $@ $^

# `else/knob` read as `knob` (b78d's list).
hvfctl-f85_kn17-hvcc: golden/hvcc/hvfctl-f85_kn17.out
	exact $@ $^
	trace $@ $^

hvfctl-f85_kn18-hvcc: golden/hvcc/hvfctl-f85_kn18.out
	exact $@ $^
	trace $@ $^

# `bang \; __hv_<midi>` remote sends into the MIDI receivers (b98's list).
hvfctl-f86_ni31-hvcc: golden/hvcc/hvfctl-f86_ni31.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_ct36-hvcc: golden/hvcc/hvfctl-f86_ct36.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_bd31-hvcc: golden/hvcc/hvfctl-f86_bd31.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_pg31-hvcc: golden/hvcc/hvfctl-f86_pg31.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_tc31-hvcc: golden/hvcc/hvfctl-f86_tc31.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_pt31-hvcc: golden/hvcc/hvfctl-f86_pt31.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_mi21-hvcc: golden/hvcc/hvfctl-f86_mi21.out
	exact $@ $^
	trace $@ $^

hvfctl-f86_mr21-hvcc: golden/hvcc/hvfctl-f86_mr21.out
	exact $@ $^
	trace $@ $^

# `bitand~ 3` with a print (cycbit's list).
hvfctl-r56_01_bitand_with_arg-hvcc: golden/hvcc/hvfctl-r56_01_bitand_with_arg.out
	exact $@ $^
	trace $@ $^
